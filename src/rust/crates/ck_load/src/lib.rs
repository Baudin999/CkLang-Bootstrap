#![forbid(unsafe_code)]

//! `ck_load` — the module loader's filesystem abstraction.
//!
//! Module resolution reads every byte through the [`FileSystem`] trait, never
//! `std::fs` directly. That lets the loader run identically against the real
//! disk (`DiskFs`, landing with the on-disk root/manifest walk — slice L1) and
//! against an in-memory tree ([`MemFs`], populated from a `.cktest` fixture's
//! pages by the harness's page pre-processor). Disk vs. memory is one trait
//! with two implementations, not two code paths through the loader.
//!
//! Design: `docs/impl/module-system/README.md#the-filesystem-abstraction`.
//! This slice lands the trait and the in-memory implementation it is first
//! exercised through; directory enumeration and `DiskFs` land with the
//! discovery (L2) and root-walk (L1) slices that consume them.

use std::collections::BTreeMap;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

/// Read access to a tree of source files, abstracted over disk vs. memory.
/// The loader depends only on this trait, so it never learns whether a build
/// reads the real filesystem or a fixture's in-memory pages.
pub trait FileSystem {
    /// Read the full UTF-8 contents of the file at `path`.
    ///
    /// # Errors
    /// [`ErrorKind::NotFound`] when no file exists at `path`; any other
    /// [`Error`] the backing store raises (permission, encoding, …).
    fn read(&self, path: &Path) -> Result<String>;
}

/// An in-memory [`FileSystem`]: a path → contents map. Built from a `.cktest`
/// fixture's pages so the loader can be exercised without touching a disk.
/// Paths are stored verbatim; callers use the absolute form the `# page:`
/// convention uses (`/src/Foo.ck`).
#[derive(Debug, Default, Clone)]
pub struct MemFs {
    files: BTreeMap<PathBuf, String>,
}

impl MemFs {
    /// An empty in-memory filesystem.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert (or overwrite) the file at `path`.
    pub fn insert(&mut self, path: impl Into<PathBuf>, contents: impl Into<String>) {
        self.files.insert(path.into(), contents.into());
    }

    /// Number of files in the store.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// Whether the store holds no files.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

impl<P, C> FromIterator<(P, C)> for MemFs
where
    P: Into<PathBuf>,
    C: Into<String>,
{
    /// Collect `(path, contents)` pairs into a [`MemFs`]. On a duplicate path
    /// the later entry wins, matching [`MemFs::insert`].
    fn from_iter<I: IntoIterator<Item = (P, C)>>(iter: I) -> Self {
        let mut fs = Self::new();
        for (path, contents) in iter {
            fs.insert(path, contents);
        }
        fs
    }
}

impl FileSystem for MemFs {
    fn read(&self, path: &Path) -> Result<String> {
        self.files.get(path).cloned().ok_or_else(|| {
            Error::new(
                ErrorKind::NotFound,
                format!("ck_load: no file at {}", path.display()),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_inserted_file() {
        let mut fs = MemFs::new();
        fs.insert("/src/Foo.ck", "mod Foo\n");
        assert_eq!(fs.read(Path::new("/src/Foo.ck")).unwrap(), "mod Foo\n");
    }

    #[test]
    fn missing_file_reports_not_found() {
        let fs = MemFs::new();
        let err = fs.read(Path::new("/nope.ck")).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn insert_overwrites_existing_path() {
        let mut fs = MemFs::new();
        fs.insert("/x.ck", "old");
        fs.insert("/x.ck", "new");
        assert_eq!(fs.len(), 1, "same path overwrites, not appends");
        assert_eq!(fs.read(Path::new("/x.ck")).unwrap(), "new");
    }

    #[test]
    fn collects_pairs_via_from_iter() {
        // The shape the page pre-processor uses: a two-file module is two
        // entries the loader later pairs.
        let fs: MemFs = [("/src/Foo.ckh", "mod Foo\n"), ("/src/Foo.ck", "mod Foo\n")]
            .into_iter()
            .collect();
        assert_eq!(fs.len(), 2);
        assert!(!fs.is_empty());
        assert_eq!(fs.read(Path::new("/src/Foo.ckh")).unwrap(), "mod Foo\n");
        assert_eq!(fs.read(Path::new("/src/Foo.ck")).unwrap(), "mod Foo\n");
    }
}
