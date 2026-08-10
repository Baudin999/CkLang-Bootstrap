//! **Which compiler is this?** — the identity a resident `ckc` is keyed on, and
//! the reason a server dies when `ckc` is rebuilt.
//!
//! A daemon that outlives its own binary is a trap with a long fuse: you edit the
//! compiler, `cargo build`, re-run your app, and spend an afternoon reading a
//! diagnostic produced by the compiler you had an hour ago. Nothing about the
//! symptom points at the daemon. So the server carries an identity, and both dies
//! and becomes unreachable the moment it stops matching.
//!
//! # What identity is honest here — and the measurement that decided it
//!
//! The candidates:
//!
//! * *A version string / git SHA* — wrong outright: the whole point is to catch
//!   the **uncommitted** edit you just built, which is exactly what a version
//!   string cannot see.
//! * *The content hash of the executable* — the most direct statement of "are
//!   these the same compiler", and the first thing this module did. It was
//!   **measured and rejected**: `ckc` is 9.3 MB, and reading and digesting it
//!   costs **1.5 ms warm, 6.6 ms cold** (`DefaultHasher`, release, page cache
//!   warm/cold). The *client* pays that on every invocation, against a served
//!   `check` whose whole budget is ~10 ms. Spending 15–50% of a latency slice's
//!   entire result to answer a question `stat` answers in microseconds is the
//!   wrong trade in precisely the slice whose reason to exist is latency.
//! * **`(path, length, mtime)`** — what this module uses. One `stat`.
//!
//! The content hash's only real advantage over the stamp is that it tolerates a
//! *byte-identical relink* without a restart. That advantage is worth **25 ms** —
//! one server restart's stdlib pre-warm, measured — paid at most once per build.
//! And it is not free of the stamp anyway: a content-hash design still has to
//! `stat` to know when to re-hash, so the stamp is load-bearing in both. One
//! notion, not two, so nothing can diverge.
//!
//! The residual risk is honest and small: bytes that change while length **and**
//! nanosecond mtime both stay put. `cargo build` rewrites the file, so it cannot
//! produce that; it takes a deliberate `cp -p` of a *different* binary onto the
//! same path.
//!
//! # The socket path is the identity
//!
//! The default socket is `<temp>/ck-serve/<identity>.sock`. A rebuilt `ckc`
//! derives a different path, so it cannot reach the old server even in the window
//! before that server notices it is obsolete: the mismatch is **structural**, not
//! merely detected. That is also why the server cannot wait for a request to
//! discover it is stale — no request will ever arrive — and why `server.rs` runs
//! a watcher rather than checking only on accept.
//!
//! The in-band identity check in the request stays regardless: it is what makes
//! an explicit `--socket` (where the user chose the path, and so *can* point two
//! builds at one socket) safe rather than merely conventional.
//!
//! The digest is `std`'s `DefaultHasher` (SipHash-1-3), the same choice
//! `ck_load::fingerprint` documents: **a cache key, not a security boundary**, and
//! no external dependency. Unlike that one, this key is compared *across
//! processes* — the client derives the path the server bound — which
//! `DefaultHasher::new()`'s fixed keys make well-defined (probed: three separate
//! processes, one digest), and which is anyway guaranteed here by both processes
//! being the same executable.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The identity itself: the executable's length and mtime.
///
/// Not a *component* of the identity — the whole of it, together with the path.
/// See the module note for the measurement that made this the content hash's
/// replacement rather than its trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Stamp {
    len: u64,
    /// `None` when the platform or filesystem does not report one, which
    /// degrades the identity to "path and length" — coarser, never falsely
    /// *equal* to a stamp that has one.
    mtime: Option<SystemTime>,
}

/// Who this compiler is: the executable it runs from, the stamp of that
/// executable, and the 16 hex characters both are digested into.
#[derive(Debug, Clone)]
pub(crate) struct BuildIdentity {
    /// The `ckc` executable this process is running from.
    pub(crate) exe: PathBuf,
    /// 16 hex characters of `(exe, stamp)` — the socket key and the handshake.
    pub(crate) hash: String,
    /// The stamp `hash` was derived from.
    stamp: Stamp,
}

impl BuildIdentity {
    /// Read this process's own identity.
    ///
    /// # Errors
    /// A message naming what could not be read. Fatal for a server (it cannot
    /// know when to die) and for a client (it cannot know which server is its
    /// own), so neither guesses.
    pub(crate) fn current() -> Result<Self, String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("could not locate this `ckc` executable: {e}"))?;
        let stamp = stamp_of(&exe).ok_or_else(|| {
            format!(
                "could not read `{}` to identify this compiler",
                exe.display()
            )
        })?;
        Ok(Self {
            hash: digest(&exe, stamp),
            exe,
            stamp,
        })
    }

    /// Has the binary under this process been **replaced** since
    /// [`Self::current`] read it?
    ///
    /// One `stat`, so it is cheap enough to ask on every accept *and* once a
    /// second from the watcher. An executable that has become unreadable
    /// (deleted, or replaced mid-write) counts as changed: the compiler this
    /// process claims to be is no longer there to be confirmed, and carrying on
    /// would be asserting an identity we can no longer check.
    pub(crate) fn rebuilt(&self) -> bool {
        stamp_of(&self.exe) != Some(self.stamp)
    }

    /// The socket this identity binds to by default:
    /// `<temp>/ck-serve/<identity>.sock`.
    pub(crate) fn default_socket(&self) -> PathBuf {
        socket_dir().join(format!("{}.sock", self.hash))
    }
}

/// The directory the default sockets live in. Its own directory (rather than the
/// temp root) so a stale socket is easy to find and to sweep.
fn socket_dir() -> PathBuf {
    std::env::temp_dir().join("ck-serve")
}

/// The 16 hex characters `(exe path, stamp)` digest to.
fn digest(exe: &Path, stamp: Stamp) -> String {
    let mut hasher = DefaultHasher::new();
    exe.hash(&mut hasher);
    stamp.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The `(len, mtime)` of `path`, or `None` when it cannot be read at all.
fn stamp_of(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(Stamp {
        len: meta.len(),
        mtime: meta.modified().ok(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch file standing in for an executable.
    fn scratch(tag: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ck-identity-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create the probe dir");
        let path = dir.join("ckc");
        std::fs::write(&path, bytes).expect("write the probe binary");
        path
    }

    /// An identity built from a path we control.
    fn identity_of(path: &Path) -> BuildIdentity {
        let stamp = stamp_of(path).expect("the probe binary stats");
        BuildIdentity {
            hash: digest(path, stamp),
            exe: path.to_path_buf(),
            stamp,
        }
    }

    /// The identity of the running test binary reads, and reads the same twice —
    /// the property the socket path depends on, and the one that would silently
    /// break a client's ability to find the server it just started.
    #[test]
    fn an_identity_is_stable_while_the_binary_is() {
        let first = BuildIdentity::current().expect("this test binary has an identity");
        let second = BuildIdentity::current().expect("…and reads it again");
        assert_eq!(
            first.hash, second.hash,
            "two reads of an unchanged executable must agree, or the socket path \
             would move under a running server"
        );
        assert_eq!(first.hash.len(), 16, "the identity is 16 hex characters");
    }

    /// An unchanged binary is not a rebuild — the check must be quiet, or the
    /// watcher would kill the server it exists to protect, once a second.
    #[test]
    fn an_unchanged_binary_does_not_read_as_rebuilt() {
        let identity = BuildIdentity::current().expect("an identity");
        assert!(
            !identity.rebuilt(),
            "nothing touched the executable, so nothing may report a rebuild"
        );
    }

    /// Rewriting the executable reads as a rebuild. This is the proposition the
    /// whole module exists for: miss it and the server answers with the compiler
    /// its caller has already replaced.
    #[test]
    fn replacing_the_binary_reads_as_a_rebuild() {
        let path = scratch("rebuilt", b"compiler one");
        let identity = identity_of(&path);
        assert!(!identity.rebuilt(), "nothing has changed yet");
        // A rebuild changes the length; `cargo` also moves the mtime, and either
        // alone is enough.
        std::fs::write(&path, b"compiler two, a different length entirely").expect("rebuild it");
        assert!(
            identity.rebuilt(),
            "a rebuilt executable must be seen, or a resident compiler serves last \
             hour's code"
        );
        drop(std::fs::remove_dir_all(
            path.parent().expect("the probe dir"),
        ));
    }

    /// A deleted executable counts as changed: an identity that can no longer be
    /// confirmed must not be assumed to still hold.
    #[test]
    fn a_deleted_binary_reads_as_a_rebuild() {
        let path = scratch("deleted", b"compiler one");
        let identity = identity_of(&path);
        std::fs::remove_file(&path).expect("delete it");
        assert!(
            identity.rebuilt(),
            "an executable that vanished cannot confirm the identity we claim"
        );
        drop(std::fs::remove_dir_all(
            path.parent().expect("the probe dir"),
        ));
    }

    /// Two different compilers derive **different sockets**, so a rebuilt `ckc`
    /// misses the old server structurally rather than merely being told off by
    /// it. Both halves matter: same-identity must also mean same socket, or a
    /// client could never find the server it started.
    #[test]
    fn a_different_compiler_derives_a_different_socket() {
        let one = scratch("sock-a", b"compiler one");
        let two = scratch("sock-b", b"compiler two, a different length entirely");
        let (a, b) = (identity_of(&one), identity_of(&two));
        assert_ne!(
            a.default_socket(),
            b.default_socket(),
            "two compilers must not share a default socket"
        );
        assert_eq!(
            a.default_socket(),
            identity_of(&one).default_socket(),
            "one compiler must always derive the same socket, or no client could \
             find the server it just started"
        );
        drop(std::fs::remove_dir_all(one.parent().expect("dir")));
        drop(std::fs::remove_dir_all(two.parent().expect("dir")));
    }

    /// The same bytes at two different paths are two different deployments, and
    /// must not share a server — the corpus differential copies `ckc` around, and
    /// a shared socket there would have one build answering for another.
    #[test]
    fn the_same_bytes_at_two_paths_are_two_compilers() {
        let one = scratch("path-a", b"identical bytes");
        let two = scratch("path-b", b"identical bytes");
        assert_ne!(
            identity_of(&one).default_socket(),
            identity_of(&two).default_socket(),
            "a copy of `ckc` elsewhere is its own deployment, not the original's"
        );
        drop(std::fs::remove_dir_all(one.parent().expect("dir")));
        drop(std::fs::remove_dir_all(two.parent().expect("dir")));
    }
}
