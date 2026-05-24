#![forbid(unsafe_code)]

//! `ck_docs_linkchecker` binary — run the docs link gate by hand.
//!
//! With no argument it checks the repository's `docs/` tree (located relative
//! to this crate at build time, so it works from any working directory). Pass
//! a path to check a different docs root:
//!
//! ```text
//! cargo run -p ck_docs_linkchecker            # checks <repo>/docs
//! cargo run -p ck_docs_linkchecker -- some/dir
//! ```
//!
//! Exits non-zero when any link is broken, so it composes into shell-level
//! gates. The authoritative gate is the `docs_have_no_broken_links` test.

use std::path::PathBuf;
use std::process::ExitCode;

use ck_docs_linkchecker::check_tree;

fn main() -> ExitCode {
    let docs_root = docs_root();
    let broken = check_tree(&docs_root);

    if broken.is_empty() {
        println!(
            "ck_docs_linkchecker: no broken links under {}",
            docs_root.display()
        );
        return ExitCode::SUCCESS;
    }

    for link in &broken {
        println!("{link}");
    }
    eprintln!(
        "\nck_docs_linkchecker: {} broken link(s) under {}",
        broken.len(),
        docs_root.display()
    );
    ExitCode::FAILURE
}

/// The docs root to check: the first CLI argument if given, else `<repo>/docs`
/// resolved from this crate's compile-time location.
fn docs_root() -> PathBuf {
    if let Some(arg) = std::env::args().nth(1) {
        return PathBuf::from(arg);
    }
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    // CARGO_MANIFEST_DIR is `<repo>/src/rust/crates/ck_docs_linkchecker`.
    // Strip four segments to reach the repo root, then descend into `docs/`.
    for _ in 0..4 {
        p = p.parent().expect("repo root").to_path_buf();
    }
    p.join("docs")
}
