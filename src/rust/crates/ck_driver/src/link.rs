//! The linker glue — "running belongs to running."
//!
//! The Cranelift backend ([`ck_lower::codegen`]) hands the driver an object
//! file's bytes; this module writes them out and invokes the host system linker
//! (`cc`) to combine them with the `ck_rt` floor static library into a runnable
//! native binary, returning its path. F3 takes that binary and runs it in the
//! `ckc` container; F2 runs it host-side only (the gating fixtures). The split is
//! the 2026-05-28 directive: *lowering* emits the object, *running* links it.
//!
//! **Static linking (F3 decision).** The link is `-static`: the binary carries
//! no dynamic-loader dependency. The `ckc` container is **Alpine** (musl libc),
//! which has no glibc dynamic loader — a dynamically-linked glibc binary fails
//! to start there (`docker exec` reports it as missing). A statically-linked
//! glibc binary has no loader to find, so it runs unchanged on musl Alpine. The
//! same static binary also runs host-side, so F2's host fixtures keep one code
//! path. See `docs/impl/runtime/02-container-orchestration.md`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// How an emitted entry object must be linked into a runnable binary — the FS1
/// staged transition (`stdlib.md` §8): the `fn main` vehicle links
/// **freestanding** (no libc, no `ck_rt`) once its body lowers freestanding,
/// while the actor path and any not-yet-converted `fn main` body keep the libc +
/// `libck_rt.a` link until FS8. A binary is all-or-nothing on libc, so the
/// compile path tells the link path which mode this object needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkMode {
    /// Link `-nostdlib -static -no-pie` against the freestanding crt (`ck_start.o`)
    /// — no libc, no `libck_rt.a` ([`link_executable_freestanding_at`]).
    Freestanding,
    /// Link `-static` against `libck_rt.a` + libc ([`link_executable_at`]) — the
    /// pre-FS8 floor link for actors and effectful `fn main` bodies.
    LibcFloor,
}

/// Locate the `ck_rt` floor static library (`libck_rt.a`) next to the running
/// executable. The staticlib is emitted to the target dir alongside `ckc`, so a
/// search up the current exe's ancestor directories finds it. Returns `None` if
/// it is absent — the caller surfaces a "build `ck_rt` first" error.
#[must_use]
pub fn find_floor_lib() -> Option<PathBuf> {
    find_near_exe("libck_rt.a")
}

/// Locate the freestanding crt object (`ck_start.o`) next to the running
/// executable — the hand-asm trampoline (`_start` + `ck_syscall`) the driver's
/// `build.rs` assembles into the profile target dir beside `libck_rt.a` and
/// `ckc` (FS1, `stdlib.md` §6.1). Found the same way as [`find_floor_lib`]: a
/// search up the current exe's ancestor directories. Returns `None` if absent —
/// the caller surfaces a "rebuild `ck_driver`" error.
#[must_use]
pub fn find_crt() -> Option<PathBuf> {
    find_near_exe("ck_start.o")
}

/// Search the running executable's ancestor directories for a sibling file
/// `name`. Both the floor staticlib and the freestanding crt land in the profile
/// target dir (or, deployed, in `~/.local/libexec` beside `ckc`), so this one
/// walk locates either.
fn find_near_exe(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// A failure to link a compiled object into a runnable binary.
#[derive(Debug)]
pub enum LinkError {
    /// Writing the object / reading back a path on the temp filesystem failed.
    Io(std::io::Error),
    /// `cc` could not be spawned (not installed / not on `PATH`).
    LinkerNotFound(std::io::Error),
    /// `cc` ran but exited non-zero; carries its captured stderr.
    LinkFailed(String),
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "link I/O error: {e}"),
            Self::LinkerNotFound(e) => write!(f, "could not run the system linker `cc`: {e}"),
            Self::LinkFailed(stderr) => write!(f, "`cc` failed to link:\n{stderr}"),
        }
    }
}

impl std::error::Error for LinkError {}

/// A monotonic suffix so concurrently-running fixtures never collide on a temp
/// path within one process.
static SEQ: AtomicU64 = AtomicU64::new(0);

/// Link `object` (Cranelift's emitted object bytes) against the `ck_rt` floor
/// static library at `floor_lib`, producing a runnable host binary named
/// `program` in a fresh temp directory. Returns the binary's path. F2's host
/// fixtures use this; `ckc run` uses [`link_executable_at`] to land the binary
/// directly in the container bind-mount.
///
/// # Errors
/// Returns [`LinkError`] if the temp files cannot be written, if `cc` cannot be
/// spawned, or if `cc` exits non-zero (the captured stderr rides along).
pub fn link_executable(object: &[u8], floor_lib: &Path) -> Result<PathBuf, LinkError> {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ck-f2-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(LinkError::Io)?;
    link_executable_at(object, floor_lib, &dir, "program")
}

/// Link `object` against the `ck_rt` floor static library at `floor_lib` into
/// `out_dir/name`, returning the binary's path. `out_dir` must already exist.
/// `ckc run` points `out_dir` at the per-session bind-mount host directory so the
/// linked binary appears at `/work/name` inside the container with no copy step
/// (the mount is the only channel — see the module docs).
///
/// # Errors
/// Returns [`LinkError`] if the object cannot be written, if `cc` cannot be
/// spawned, or if `cc` exits non-zero (the captured stderr rides along).
pub fn link_executable_at(
    object: &[u8],
    floor_lib: &Path,
    out_dir: &Path,
    name: &str,
) -> Result<PathBuf, LinkError> {
    let object_path = out_dir.join(format!("{name}.o"));
    let binary_path = out_dir.join(name);
    std::fs::write(&object_path, object).map_err(LinkError::Io)?;

    // `cc` drives the platform's startfiles + system linker: it provides `crt0`
    // (which calls our emitted `main`) and resolves the floor's `ck_rt_exit_code`
    // out of the static archive. Rust's staticlib bundles the std symbols `main`
    // pulls in. `-lm` covers the floor's libm references on glibc. `-static`
    // produces a loader-free binary so it runs inside the musl Alpine container
    // (which has no glibc dynamic loader) as well as host-side. `-s` strips the
    // symbol table and debug info at link time (~3.9 MB of the emitted program is
    // DWARF the program never needs): observability is the meta stream, not the
    // binary's DWARF, so stripping does not affect what the program observes. One
    // link flag covers both entry points; no separate `strip` spawn.
    let output = Command::new("cc")
        .arg("-static")
        .arg("-s")
        .arg(&object_path)
        .arg(floor_lib)
        .arg("-o")
        .arg(&binary_path)
        .arg("-lm")
        .output()
        .map_err(LinkError::LinkerNotFound)?;

    if !output.status.success() {
        return Err(LinkError::LinkFailed(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    Ok(binary_path)
}

/// Link `object` (the emitted **`ck_entry`** program object) against the
/// freestanding crt at `crt` into `out_dir/name` — the FS1 no-libc link
/// (`stdlib.md` §8). Returns the binary's path. `out_dir` must already exist.
///
/// This is the freestanding sibling of [`link_executable_at`]: **no** libc, **no**
/// `libck_rt.a`, **no** `-lm`. `-nostdlib` drops the C runtime and standard
/// libraries; `-static` produces a loader-free binary (so it runs in the musl
/// Alpine container with no dynamic loader); `-no-pie` fixes a non-PIE static ELF
/// whose entry ABI matches the hand-asm `_start` (a default-PIE static
/// `-nostdlib` binary has a different entry ABI and will not start). The result
/// has an empty `NEEDED`, no undefined symbols, and no libc/`ck_rt` symbols — the
/// FS1 acceptance properties (`stdlib.md` §7). The crt supplies `_start`, which
/// calls the object's `ck_entry` then exits via `ck_syscall(231, code)`.
///
/// # Errors
/// Returns [`LinkError`] if the object cannot be written, if `cc` cannot be
/// spawned, or if `cc` exits non-zero (the captured stderr rides along).
pub fn link_executable_freestanding_at(
    object: &[u8],
    crt: &Path,
    out_dir: &Path,
    name: &str,
) -> Result<PathBuf, LinkError> {
    let object_path = out_dir.join(format!("{name}.o"));
    let binary_path = out_dir.join(name);
    std::fs::write(&object_path, object).map_err(LinkError::Io)?;

    let output = Command::new("cc")
        .arg("-nostdlib")
        .arg("-static")
        .arg("-no-pie")
        .arg(&object_path)
        .arg(crt)
        .arg("-o")
        .arg(&binary_path)
        .output()
        .map_err(LinkError::LinkerNotFound)?;

    if !output.status.success() {
        return Err(LinkError::LinkFailed(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    Ok(binary_path)
}
