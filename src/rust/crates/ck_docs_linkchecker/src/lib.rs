#![forbid(unsafe_code)]

//! Documentation link checker — a quality gate over the repository's `docs/`
//! tree.
//!
//! Markdown in `docs/` is dense with intra-repo links: `[text](../effects.md)`,
//! `[text](type_path.md#bytes)`, `[text](../../plan.md)`. As the docs evolve,
//! these rot — a heading gets renamed, a file moves, a stub link like
//! `[project memory]` never gets a real target. A rotted link is invisible
//! until a reader (human or AI) follows it.
//!
//! This crate finds them mechanically. [`check_tree`] walks every `.md` file
//! under a docs root, extracts every inline link, and reports the ones whose
//! target file does not exist ([`Problem::MissingFile`]) or whose `#anchor`
//! does not match any heading in the target file ([`Problem::MissingAnchor`]).
//! External links (`http://`, `https://`, `mailto:`) are out of scope — this
//! gate guards repo-internal integrity only.
//!
//! It runs in two layers, both enforcing the same contract:
//! - the `docs_have_no_broken_links` test (`tests/docs_links.rs`), which
//!   `cargo test` and the pre-commit hook run; and
//! - the `ck_docs_linkchecker` binary (`src/main.rs`), for running the check
//!   by hand and reading the full report.

mod anchors;
mod links;
mod slug;

pub use slug::slugify;

use std::fmt;
use std::path::{Component, Path, PathBuf};

/// A link in a docs file whose target could not be resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenLink {
    /// File containing the link, relative to the repository root.
    pub file: PathBuf,
    /// 1-based line number of the link within `file`.
    pub line: usize,
    /// The link target exactly as written (e.g. `../effects.md#name-uniqueness`).
    pub target: String,
    /// Why the target failed to resolve.
    pub problem: Problem,
}

/// The reason a link target did not resolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// The target file does not exist on disk.
    MissingFile,
    /// The target file exists but contains no heading matching the `#anchor`.
    MissingAnchor,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Problem::MissingFile => "missing file",
            Problem::MissingAnchor => "missing anchor",
        })
    }
}

impl fmt::Display for BrokenLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}  [{}]  {}",
            self.file.display(),
            self.line,
            self.problem,
            self.target
        )
    }
}

/// Check every Markdown file under `docs_root` for broken intra-repo links.
///
/// Returns the broken links sorted by containing file then line. Paths in the
/// result are relative to the repository root (the parent of `docs_root`) so
/// they print as clickable `docs/...:line` locations.
///
/// # Panics
///
/// Panics if a `.md` file under `docs_root` exists but cannot be read. For a
/// quality gate this is the right failure: an unreadable doc is a real
/// problem, not something to skip silently.
#[must_use]
pub fn check_tree(docs_root: &Path) -> Vec<BrokenLink> {
    let repo_root = docs_root.parent().unwrap_or(docs_root);
    let mut md_files = Vec::new();
    collect_markdown(docs_root, &mut md_files);
    // `docs/old/` is the archive: frozen snapshots of superseded plans, kept for
    // history but never leading (see `plan.md` "Deferred / archived"). Their
    // links point at the pre-restructure layout on purpose, so the archive is
    // out of scope for the link gate — only live docs must stay linked.
    let archived = docs_root.join("old");
    md_files.retain(|f| !f.starts_with(&archived));
    md_files.sort();

    let mut out = Vec::new();
    for file in &md_files {
        check_file(file, repo_root, &mut out);
    }
    out
}

/// Validate every link in `file`, pushing any breakages into `out`.
fn check_file(file: &Path, repo_root: &Path, out: &mut Vec<BrokenLink>) {
    let text = std::fs::read_to_string(file)
        .unwrap_or_else(|e| panic!("ck_docs_linkchecker: cannot read {}: {e}", file.display()));
    for (line, target) in links::extract(&text) {
        if let Some(problem) = classify(file, &target, repo_root) {
            out.push(BrokenLink {
                file: relative_to(file, repo_root),
                line,
                target,
                problem,
            });
        }
    }
}

/// Resolve a single link target against the file that contains it. Returns
/// `None` when the link is fine (or external / out of scope).
///
/// `repo_root` bounds the checker's scope: a target that normalizes to a path
/// *outside* the repo (e.g. `docs/editor.md`'s `../../CkEditor`, pointing at a
/// sibling repo) is out of scope — the checker guards repo-internal integrity
/// only, the same reason `http://` links are skipped. Such a link is also
/// checkout-relative: it resolves correctly from the canonical clone but lands
/// elsewhere from a git worktree, so asserting its existence is not our job.
fn classify(from_file: &Path, target: &str, repo_root: &Path) -> Option<Problem> {
    if is_external(target) {
        return None;
    }
    let (file_part, anchor) = split_target(target);

    let resolved = if file_part.is_empty() {
        // Pure `#anchor` link — same file.
        from_file.to_path_buf()
    } else {
        let base = from_file.parent().unwrap_or(from_file);
        normalize(&base.join(file_part))
    };

    if !resolved.starts_with(repo_root) {
        // Escapes the repository — a sibling repo or other out-of-tree target.
        // Out of scope, like an external URL.
        return None;
    }

    if !resolved.exists() {
        // `exists`, not `is_file`: a link may legitimately point at a
        // directory (e.g. `[design docs](../)`).
        return Some(Problem::MissingFile);
    }
    if let Some(anchor) = anchor {
        // Anchors are only meaningful for Markdown files. A directory or a
        // non-`.md` target with an anchor is left unchecked.
        if is_markdown(&resolved)
            && resolved.is_file()
            && !anchors::collect(&resolved).contains(anchor)
        {
            return Some(Problem::MissingAnchor);
        }
    }
    None
}

fn is_external(target: &str) -> bool {
    target.starts_with("http://") || target.starts_with("https://") || target.starts_with("mailto:")
}

/// Split `file.md#anchor` into (`file.md`, Some("anchor")). An empty anchor
/// (`file.md#`) is treated as no anchor.
fn split_target(target: &str) -> (&str, Option<&str>) {
    match target.split_once('#') {
        Some((file, anchor)) if !anchor.is_empty() => (file, Some(anchor)),
        Some((file, _)) => (file, None),
        None => (target, None),
    }
}

fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "md")
}

/// Lexically normalize a path: resolve `.` and `..` components without
/// touching the filesystem. Used so `docs/stdlib/../effects.md` resolves to
/// `docs/effects.md` before the existence check.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn relative_to(path: &Path, base: &Path) -> PathBuf {
    path.strip_prefix(base)
        .map_or_else(|_| path.to_path_buf(), Path::to_path_buf)
}

/// Recursively collect every `.md` file under `dir` into `out`.
fn collect_markdown(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_markdown(&path, out);
        } else if is_markdown(&path) {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_links_are_skipped() {
        let repo = Path::new("/repo");
        assert_eq!(
            classify(Path::new("/repo/docs/x.md"), "https://example.com", repo),
            None
        );
        assert_eq!(
            classify(Path::new("/repo/docs/x.md"), "mailto:a@b.c", repo),
            None
        );
    }

    #[test]
    fn links_escaping_the_repo_are_out_of_scope() {
        // `docs/editor.md` → `../../CkEditor` resolves to `/CkEditor`, outside
        // the repo root, so it is skipped rather than reported missing. This is
        // why the gate stays green from a git worktree, where the relative hop
        // would otherwise land on a nonexistent path.
        assert_eq!(
            classify(
                Path::new("/repo/docs/editor.md"),
                "../../CkEditor",
                Path::new("/repo")
            ),
            None
        );
    }

    #[test]
    fn split_target_handles_anchors() {
        assert_eq!(split_target("a.md#b"), ("a.md", Some("b")));
        assert_eq!(split_target("a.md"), ("a.md", None));
        assert_eq!(split_target("a.md#"), ("a.md", None));
        assert_eq!(split_target("#local"), ("", Some("local")));
    }

    #[test]
    fn normalize_resolves_parent_dirs() {
        assert_eq!(
            normalize(Path::new("docs/stdlib/../effects.md")),
            PathBuf::from("docs/effects.md")
        );
        assert_eq!(
            normalize(Path::new("docs/./a/./b.md")),
            PathBuf::from("docs/a/b.md")
        );
    }
}
