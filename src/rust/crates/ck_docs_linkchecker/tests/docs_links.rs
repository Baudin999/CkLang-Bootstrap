//! Quality gate: the `docs/` tree must contain no broken intra-repo links.
//!
//! Runs as a unit test so `cargo test` and the pre-commit hook both enforce
//! it — the same two-layer wiring `ck_driver`'s architectural-rule tests use.
//! A renamed heading or moved file fails this test loudly instead of leaving
//! a silently-dead link for the next reader to trip over.

use std::path::PathBuf;

use ck_docs_linkchecker::check_tree;

#[test]
fn docs_have_no_broken_links() {
    let docs_root = repo_root().join("docs");
    assert!(
        docs_root.is_dir(),
        "expected docs/ at {}",
        docs_root.display()
    );

    let broken = check_tree(&docs_root);
    assert!(
        broken.is_empty(),
        "ck_docs_linkchecker found {} broken link(s):\n  - {}\n\n\
         Resolve by: (a) fixing the link target, (b) renaming the heading the \
         anchor points at, or (c) removing the dead link.",
        broken.len(),
        broken
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n  - ")
    );
}

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR is `<repo>/src/rust/crates/ck_docs_linkchecker`.
    // Strip four segments to reach the repo root where `docs/` lives.
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..4 {
        p = p.parent().expect("repo root").to_path_buf();
    }
    p
}
