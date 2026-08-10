//! The content fingerprint of one unit's source tree — the "what did we
//! compile?" half of an in-process artifact cache key.
//!
//! A process that compiles many projects against one stdlib rebuilds the
//! byte-identical stdlib front-end artifact every time (`ck_driver`'s matcher
//! harness + claim table + loaded closure). Memoizing it on the stdlib *path*
//! alone would be a staleness bug the first time a test edits a stdlib file
//! mid-process: the second compile would silently read the first one's parse.
//! [`unit_fingerprint`] is what makes the key honest — a digest over both the
//! **set of files** the tree holds and their **bytes**, so an edit, an addition
//! and a removal each change it.
//!
//! It reads through the loader's own [`FileSystem`] abstraction, so it digests
//! exactly the bytes a subsequent [`crate::load_project`] would ingest, disk or
//! memory, and it walks the whole tree rather than re-deriving the discovery
//! rules (L2's `<root>/src`-or-`<root>` choice) — a strict superset, so the
//! digest can only ever be *too* sensitive, never too blind.
//!
//! This is a **cache key, not a security boundary**: the digest is `std`'s
//! [`DefaultHasher`] (SipHash-1-3), which costs no dependency (the front-end
//! crates are deliberately zero-external-dependency) and runs well under a
//! millisecond over the 375 KB stdlib against a 12.5 ms rebuild. It carries no
//! cross-process stability promise, and needs none — the cache it keys lives and
//! dies with one process.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::FileSystem;

/// A 64-bit digest of every file in the tree rooted at `root`: each file's path
/// **and** its contents, in a path-sorted order ([`FileSystem::read_dir`] leaves
/// order unspecified), plus the file count. Two calls agree exactly when the
/// tree is unchanged.
///
/// A missing or unreadable `root` digests as an empty tree — a caller keying a
/// cache on this sees a stable "nothing here" rather than a wrong hit, and the
/// load it is about to run will raise the real diagnostic.
#[must_use]
pub fn unit_fingerprint(fs: &dyn FileSystem, root: &Path) -> u64 {
    let mut files = Vec::new();
    collect(fs, root, &mut files);
    files.sort();
    let mut hasher = DefaultHasher::new();
    // The SET of files: hashing the count as well as each path means a removal
    // cannot be masked by an addition that happens to re-balance the byte stream.
    files.len().hash(&mut hasher);
    for path in &files {
        path.hash(&mut hasher);
        match fs.read(path) {
            Ok(text) => text.hash(&mut hasher),
            // Unreadable is itself a fact worth keying on: a file that becomes
            // unreadable (or non-UTF-8) must flip the digest, not be skipped.
            Err(e) => e.kind().hash(&mut hasher),
        }
    }
    hasher.finish()
}

/// Every non-directory entry beneath `dir`, recursively. An unreadable
/// directory contributes nothing — the load that follows reports it.
///
/// Recursion is bounded by the tree's own depth; a symlink is not a directory
/// to [`FileSystem::read_dir`] (it reports the link, not its target), so a
/// symlink cycle cannot loop this walk.
fn collect(fs: &dyn FileSystem, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs.read_dir(dir) else {
        return;
    };
    for entry in entries {
        if entry.is_dir {
            collect(fs, &entry.path, out);
        } else {
            out.push(entry.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemFs;

    fn tree() -> MemFs {
        [("/u/project.ck", "mod Project"), ("/u/A.ck", "mod A")]
            .into_iter()
            .collect()
    }

    #[test]
    fn same_tree_digests_the_same() {
        let root = Path::new("/u");
        assert_eq!(
            unit_fingerprint(&tree(), root),
            unit_fingerprint(&tree(), root),
            "a fingerprint over an unchanged tree is stable"
        );
    }

    #[test]
    fn an_edit_changes_the_digest() {
        let root = Path::new("/u");
        let mut edited = tree();
        edited.insert("/u/A.ck", "mod A // edited");
        assert_ne!(
            unit_fingerprint(&tree(), root),
            unit_fingerprint(&edited, root),
            "editing a file's bytes must invalidate"
        );
    }

    #[test]
    fn adding_and_removing_a_file_changes_the_digest() {
        let root = Path::new("/u");
        let mut added = tree();
        added.insert("/u/B.ck", "");
        assert_ne!(
            unit_fingerprint(&tree(), root),
            unit_fingerprint(&added, root),
            "the SET of files is part of the key: an addition must invalidate"
        );
        let removed: MemFs = [("/u/project.ck", "mod Project")].into_iter().collect();
        assert_ne!(
            unit_fingerprint(&tree(), root),
            unit_fingerprint(&removed, root),
            "…and so must a removal"
        );
    }

    #[test]
    fn a_nested_file_is_digested_too() {
        let root = Path::new("/u");
        let mut nested = tree();
        nested.insert("/u/src/C.ck", "mod C");
        assert_ne!(
            unit_fingerprint(&tree(), root),
            unit_fingerprint(&nested, root),
            "the walk recurses: a file in a subdirectory counts"
        );
    }

    #[test]
    fn an_absent_root_digests_as_an_empty_tree() {
        assert_eq!(
            unit_fingerprint(&tree(), Path::new("/nope")),
            unit_fingerprint(&MemFs::new(), Path::new("/nope")),
            "a root with no files is a stable digest, not a panic"
        );
    }
}
