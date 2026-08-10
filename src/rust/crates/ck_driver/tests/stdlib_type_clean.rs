//! The **stdlib type-clean** gate (alloc slice): the freestanding stdlib closure
//! (`tests/corpus/stdlib`) reports **zero** type-stage diagnostics.
//!
//! `ckc check` runs resolution PLUS the type checker (F5a), the same well-typed
//! judgement `ckc run` makes. The stdlib is the floor every corpus app links
//! against, so a single unpinned word-width literal (E0702 — `i64` argument into
//! a `usize`/`u64` parameter) or any other type error there is a latent break in
//! every downstream binary. This gate makes that an ERROR: it fails the build the
//! moment any stdlib unit stops type-checking, holding the closure at the
//! zero-diagnostic bar the alloc slice brought it to (every `Floor::address_at`
//! offset, `Alloc::os_acquire` size, and wire offset pinned to its word width;
//! the `openat` path spelled through `Bytes::of_str`).
//!
//! Pure front-end (no container, no linker), so it runs everywhere `cargo test`
//! does — no Docker gate, no `#[ignore]`.

use std::path::PathBuf;

/// The stdlib closure type-checks with no diagnostics — resolution and the type
/// stage both clean over every `.ck` unit under `tests/corpus/stdlib`.
#[test]
fn freestanding_stdlib_closure_is_type_clean() {
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    // The stdlib is its own closure: check it against itself, exactly as
    // `ckc check <stdlib> --stdlib <stdlib>` does. `closure_check_diagnostics`
    // omits clean files, so a non-empty result IS the set of offending units.
    let (_, files) = ck_driver::app::closure_check_diagnostics(&stdlib, &stdlib);

    if !files.is_empty() {
        let mut report = String::new();
        for (path, src, diagnostics) in &files {
            let path_str = path.display().to_string();
            report.push_str(&ck_diag::render_file(
                diagnostics,
                &path_str,
                src,
                ck_diag::Style::Plain,
            ));
            report.push('\n');
        }
        panic!(
            "the freestanding stdlib closure must be type-clean, but {} unit(s) \
             reported diagnostics:\n\n{report}",
            files.len(),
        );
    }
}

/// The repo root, four parents above this crate's manifest dir
/// (`<repo>/src/rust/crates/ck_driver`).
fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut ancestors = manifest.ancestors();
    for _ in 0..4 {
        let _ = ancestors.next();
    }
    ancestors
        .next()
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}
