//! `DiskFs` — the production [`FileSystem`] backed by the real filesystem.
//!
//! A thin shell over `std::fs`: it is the *only* place in the loader that
//! touches the disk, so every other step runs identically against [`MemFs`]
//! (`docs/impl/module-system/README.md#the-filesystem-abstraction`). Paths are
//! used verbatim — the caller decides absolute vs. relative-to-cwd.

use std::io::Result;
use std::path::Path;

use crate::{DirEntry, FileSystem};

/// A [`FileSystem`] reading the real disk. Stateless: each call resolves its
/// path against the process's view of the filesystem.
#[derive(Debug, Default, Clone, Copy)]
pub struct DiskFs;

impl DiskFs {
    /// A handle to the real filesystem.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl FileSystem for DiskFs {
    fn read(&self, path: &Path) -> Result<String> {
        std::fs::read_to_string(path)
    }

    fn read_dir(&self, dir: &Path) -> Result<Vec<DirEntry>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            out.push(DirEntry {
                is_dir: entry.file_type()?.is_dir(),
                path: entry.path(),
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_real_file_and_lists_its_dir() {
        // Exercise the production path against this crate's own source tree —
        // no fixture writes, just read the file we are sitting in.
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let fs = DiskFs::new();
        let lib = fs.read(&here.join("disk.rs")).expect("read own source");
        assert!(lib.contains("struct DiskFs"));

        let entries = fs.read_dir(&here).expect("list src/");
        assert!(
            entries
                .iter()
                .any(|e| !e.is_dir && e.path.file_name().is_some_and(|n| n == "disk.rs")),
            "src/ listing includes this file: {entries:?}"
        );
    }

    #[test]
    fn missing_path_is_not_found() {
        let fs = DiskFs::new();
        let err = fs
            .read(Path::new("/ck_load/definitely/not/here.ck"))
            .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    }
}
