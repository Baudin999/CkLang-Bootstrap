//! Smoke-run a corpus subtree through the parser. Lives behind
//! `#[ignore]` so the default `cargo test` stays deterministic — invoke
//! via `./scripts/test.sh --corpus[:NAME[:FILE]]`, which sets
//! `CK_CORPUS_FILTER` and passes `--ignored --nocapture` through to
//! cargo test.
//!
//! Filter values (`CK_CORPUS_FILTER`):
//!
//! | Value             | Walks                                          |
//! |-------------------|------------------------------------------------|
//! | unset, empty, `*` | every `tests/corpus/<dir>/` that exists        |
//! | `types`           | only `tests/corpus/types/`                     |
//! | `types/Roles.ck`  | only that one file                             |
//!
//! Per the corpus README (`tests/corpus/README.md`) the apps are real,
//! complete programs deliberately written in FUTURE CkLang — so a
//! non-empty diagnostics list is the expected state today, not a bug.
//! The test prints, asserts that the filter matched at least one file,
//! and otherwise leaves the picture for a human reader.

use ck_diag::Diagnostic;
use ck_lex::lex;
use ck_parser::parse;
use ck_span::FileId;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[test]
#[ignore = "opt-in via scripts/test.sh --corpus"]
fn corpus_smoke() {
    let root = corpus_root();
    let filter = env::var("CK_CORPUS_FILTER").unwrap_or_default();
    let targets = resolve_targets(&root, &filter);

    assert!(
        !targets.is_empty(),
        "no .ck files found under {} for filter {filter:?}",
        root.display()
    );

    println!("\n--- corpus smoke ({} file(s)) ---", targets.len());
    let mut clean = 0usize;
    for (rel, abs) in &targets {
        let src = fs::read_to_string(abs).unwrap_or_else(|e| panic!("read {}: {e}", abs.display()));
        let out = parse(FileId(0), lex(FileId(0), &src));
        if out.diagnostics.is_empty() {
            clean += 1;
            println!("  OK     {rel}");
        } else {
            println!("  DIAGS  {rel} ({} diagnostics)", out.diagnostics.len());
            for diag in &out.diagnostics {
                println!("           {:>6} @ {}", diag.code, fmt_line_col(diag, &src));
            }
        }
    }
    println!(
        "--- {clean}/{} files parse with zero diagnostics ---\n",
        targets.len()
    );
}

/// Project-relative `tests/corpus/` directory.
fn corpus_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .ancestors()
        .nth(4)
        .expect("project root above src/rust/crates/ck_parser")
        .join("tests/corpus")
}

/// Resolve `filter` into a list of `(relative_label, absolute_path)` pairs.
fn resolve_targets(root: &Path, filter: &str) -> Vec<(String, PathBuf)> {
    let filter = filter.trim();
    if filter.is_empty() || filter == "*" {
        return walk_corpus(root);
    }
    let target = root.join(filter);
    if target.is_file() {
        return vec![(filter.to_string(), target)];
    }
    if target.is_dir() {
        return walk_dir(&target, filter);
    }
    panic!(
        "CK_CORPUS_FILTER={filter:?} did not resolve to a file or directory under {}",
        root.display()
    );
}

/// Walk every immediate subdirectory of `tests/corpus/` and collect its
/// `.ck` files (sorted by corpus name, then by filename).
fn walk_corpus(root: &Path) -> Vec<(String, PathBuf)> {
    let mut corpora: Vec<PathBuf> = read_dir_sorted(root)
        .into_iter()
        .filter(|p| p.is_dir())
        .collect();
    corpora.sort();
    let mut out = Vec::new();
    for corpus in corpora {
        let name = corpus
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("?")
            .to_string();
        out.extend(walk_dir(&corpus, &name));
    }
    out
}

/// Collect `.ck` files in `dir`, labeling each `<prefix>/<filename>`.
fn walk_dir(dir: &Path, prefix: &str) -> Vec<(String, PathBuf)> {
    let mut files: Vec<PathBuf> = read_dir_sorted(dir)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "ck"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("?");
            (format!("{prefix}/{name}"), p)
        })
        .collect()
}

fn read_dir_sorted(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    paths.sort();
    paths
}

fn fmt_line_col(diag: &Diagnostic, src: &str) -> String {
    let start = diag.span.start.to_usize().min(src.len());
    let prefix = &src[..start];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let col = prefix.rfind('\n').map_or(start, |nl| start - nl - 1) + 1;
    format!("{line}:{col}")
}
