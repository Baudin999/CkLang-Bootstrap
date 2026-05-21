//! Filesystem tree model. Recursively walks a root and produces a
//! `FileNode` tree, filtered to the file kinds the playground knows how
//! to inspect (`.ck`, `.cktest`). Directories with no visible descendants
//! are dropped so the tree doesn't show empty branches.
//!
//! Modeled on `CkWriter`'s `book/tree.rs` — the simplest tree-of-paths
//! shape that fits in one file and has no third-party deps.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct FileNode {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub children: Vec<FileNode>,
}

impl FileNode {
    /// Build a `FileNode` rooted at `root`. The root itself is always a
    /// directory in the returned tree, even if `root` is unreadable (in
    /// which case `children` is empty).
    #[must_use]
    pub fn build(root: &Path) -> Self {
        let name = root
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned();
        Self {
            name,
            path: root.to_path_buf(),
            is_dir: true,
            children: read_dir_filtered(root),
        }
    }
}

fn read_dir_filtered(dir: &Path) -> Vec<FileNode> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut out: Vec<FileNode> = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        if !is_visible(&name, is_dir) {
            continue;
        }
        if is_dir {
            let children = read_dir_filtered(&path);
            // Skip directories that recursively contain nothing of
            // interest — keeps the tree from filling with empty branches
            // (e.g. `target/`, build artifacts).
            if children.is_empty() {
                continue;
            }
            out.push(FileNode {
                name,
                path,
                is_dir,
                children,
            });
        } else {
            out.push(FileNode {
                name,
                path,
                is_dir,
                children: Vec::new(),
            });
        }
    }

    out.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => a
            .name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase()),
    });
    out
}

/// Files and directories the playground is interested in showing.
/// `target/`, `node_modules/`, and dotfiles are excluded; only `.ck` and
/// `.cktest` files appear as leaves.
fn is_visible(name: &str, is_dir: bool) -> bool {
    if name.starts_with('.') {
        return false;
    }
    if is_dir {
        return !matches!(name, "target" | "node_modules" | "out" | "dist");
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    matches!(ext.as_deref(), Some("ck" | "cktest" | "ckh"))
}
