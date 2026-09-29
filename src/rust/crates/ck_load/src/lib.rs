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
//! The trait and the in-memory implementation landed first; directory
//! enumeration ([`FileSystem::read_dir`]) and the on-disk [`DiskFs`] landed
//! with the discovery (L2) and root-walk (L1) slices in [`loader`], which read
//! every byte through this trait.

use std::collections::BTreeMap;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

mod disk;
pub use disk::DiskFs;

mod manifest;
pub use manifest::{Dependency, Manifest};

/// How a page that may hold a `config { … }` block is parsed and checked.
pub mod config;

mod program;
pub use program::{Instance, InstanceBinding, Roster};

/// The roster's closure-wide obligations — E0607 (the actor exists) and E0762
/// (owner ruling #48: it is not ALSO dynamically spawned).
mod roster;
pub use roster::SpawnSite;

mod derive;

mod desugar;
pub use desugar::{
    DEFAULT_TICK_INTERVAL_NS, DesugaredModule, Expansions, MIN_TICK_INTERVAL_NS, MailboxSpec,
    PlexSeat, ReceiveTier, ReceiverOp, RegionSeat, ReleaseSeat, SendSite, TypeSeat, WidthSeat,
    desugar_actors,
};

mod fingerprint;
pub use fingerprint::unit_fingerprint;

mod loader;
mod resume;
pub use resume::load_project_resumed;

pub use loader::{
    LoadedFile, LoadedKind, LoadedProject, find_root, load_project, load_project_with_matcher,
};

/// Whether `code` is one of THIS crate's own diagnostics — raised by the §2a
/// actor desugar itself (`ck_load::desugar`) or by the cross-file check that
/// runs once the whole closure has loaded (`ck_load::loader::check_unhandled_sends`).
///
/// Every one of these is anchored to a span in the AUTHOR's WRITTEN source —
/// never the desugar's GENERATED text, because the desugar is source-to-
/// source and re-parsed (`plan_actor_state.md` §2a): once a page declares an
/// actor, [`LoadedFile::src`] and its `tree` are the GENERATED text, but a
/// diagnostic about a destructuring binder the desugar cannot splice, a
/// `spawn`+`stop()` pair it refuses, a duplicate `receive<T>`, an
/// unqualified send payload, or a message no declared `receive` accepts, is
/// a fact about what the AUTHOR wrote — rendering it against the generated
/// text would show the wrong line, or no line the reader ever wrote at all
/// (T7). A caller with BOTH texts (`ck_driver`'s `written_src` /
/// [`LoadedFile::written_src`]) renders a diagnostic in this set against the
/// WRITTEN one and everything else — parser, resolver, type-checker — against
/// the ordinary one.
///
/// A closed, hand-maintained set rather than a numeric range: the desugar's
/// codes are not contiguous (E0311 is reserved elsewhere) and nothing else in
/// the compiler should casually start minting `E03xx` codes assuming they'd
/// pick this up for free.
#[must_use]
pub fn is_desugar_native(code: &str) -> bool {
    matches!(
        code,
        "E0306" | "E0307" | "E0312" | "E0315" | "E0316" | "E0736" | "E0737"
    )
}

/// One entry returned by [`FileSystem::read_dir`]: a child path and whether it
/// is itself a directory (so the loader can pick `<root>/src` vs. recurse into
/// a nested unit) without a second filesystem call.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DirEntry {
    pub path: PathBuf,
    pub is_dir: bool,
}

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

    /// List the immediate entries directly under `dir` (files and
    /// subdirectories, not recursive). Order is unspecified — callers that
    /// need determinism sort the result.
    ///
    /// # Errors
    /// [`ErrorKind::NotFound`] when `dir` does not exist; any other [`Error`]
    /// the backing store raises.
    fn read_dir(&self, dir: &Path) -> Result<Vec<DirEntry>>;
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

    /// Synthesize directory entries from the stored path set: every file whose
    /// parent is `dir` is a file entry; every file nested deeper contributes
    /// its first path component under `dir` as a subdirectory entry. A
    /// component that appears both ways stays a directory. Unlike a real
    /// filesystem there are no empty directories, so a `dir` no stored path
    /// lies under is reported [`ErrorKind::NotFound`].
    fn read_dir(&self, dir: &Path) -> Result<Vec<DirEntry>> {
        let mut entries: BTreeMap<PathBuf, bool> = BTreeMap::new();
        for path in self.files.keys() {
            let Ok(rel) = path.strip_prefix(dir) else {
                continue;
            };
            let mut comps = rel.components();
            let Some(first) = comps.next() else {
                continue; // `path` is `dir` itself, not a child.
            };
            let child = dir.join(first.as_os_str());
            let is_dir = comps.next().is_some();
            let slot = entries.entry(child).or_insert(is_dir);
            *slot = *slot || is_dir;
        }
        if entries.is_empty() {
            return Err(Error::new(
                ErrorKind::NotFound,
                format!("ck_load: no directory at {}", dir.display()),
            ));
        }
        Ok(entries
            .into_iter()
            .map(|(path, is_dir)| DirEntry { path, is_dir })
            .collect())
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
    fn read_dir_lists_files_and_synthesizes_subdirs() {
        let fs: MemFs = [
            ("/app/project.ck", "x"),
            ("/app/Main.ck", "x"),
            ("/app/src/Lib.ck", "x"),
        ]
        .into_iter()
        .collect();
        let entries = fs.read_dir(Path::new("/app")).unwrap();
        assert_eq!(
            entries,
            vec![
                DirEntry {
                    path: PathBuf::from("/app/Main.ck"),
                    is_dir: false
                },
                DirEntry {
                    path: PathBuf::from("/app/project.ck"),
                    is_dir: false
                },
                DirEntry {
                    path: PathBuf::from("/app/src"),
                    is_dir: true
                },
            ],
            "immediate children only; `src` is a synthesized directory"
        );
    }

    #[test]
    fn read_dir_on_unknown_dir_is_not_found() {
        let fs: MemFs = [("/app/Main.ck", "x")].into_iter().collect();
        let err = fs.read_dir(Path::new("/nope")).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::NotFound);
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
