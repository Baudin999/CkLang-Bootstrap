//! The **FS4 `Floor::store`/`Floor::load` width-refusal** gate (E0743): the
//! one-word machine leaves REFUSE a multi-word `T`.
//!
//! `Floor::store`/`Floor::load` are pure ONE-word machine leaves
//! (`intrinsic.store`/`.load`, emitted 1:1). A multi-word `T` — a `Region` is a
//! two-word `{ offset, size }` record — persisted through them would silently
//! store/reload a single frame word (the value's frame POINTER), not the value
//! (the bug the clock/scheduler stones hit before the two-word-slot rewrite).
//! The FS4 width path (`collect_mem_types`) refuses it with the honest spanned
//! **E0743**, layout-derived (`T`'s flattened machine-word count via the record
//! value law), never the type's name — pointing at `Alloc::write::<R>` as the
//! multi-word home. A one-word `T` (an `Int`, a single-field record) is
//! unaffected.
//!
//! Compile-only (the refusal is a front-end/lowering diagnostic — no container,
//! no link), the `wide_state` negative-fixture precedent.

use std::path::PathBuf;

use ck_driver::compile::compile_project_object;

/// The `tests/fixtures/mem/<name>` error-fixture project.
fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("mem")
        .join(name)
}

/// The live freestanding stdlib every gate compiles against.
fn corpus_stdlib() -> PathBuf {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root is four levels above the crate manifest")
        .to_path_buf();
    repo.join("tests").join("corpus").join("stdlib")
}

/// A `Floor::store::<Pair>` of a two-word record is the honest E0743 — the
/// leaf, the type, its word count, and `Alloc::write` as the multi-word home.
#[test]
fn a_multiword_store_reports_the_honest_width_refusal() {
    let err = compile_project_object(
        &fixture("multiword_store"),
        &corpus_stdlib(),
        ck_codegen::BackendOpt::default(),
    )
    .expect_err("a two-word `Pair` cannot ride the one-word `store` leaf");
    let msg = err.to_string();
    assert!(
        msg.contains("E0743"),
        "the refusal must carry the E0743 code; was:\n{msg}"
    );
    assert!(
        msg.contains("Floor::store") && msg.contains("Pair"),
        "the error names the leaf and the offending type; was:\n{msg}"
    );
    assert!(
        msg.contains('2') && msg.to_lowercase().contains("word"),
        "the error states the machine-word count; was:\n{msg}"
    );
    assert!(
        msg.contains("Alloc::write"),
        "the error points at `Alloc::write::<R>` as the multi-word home; was:\n{msg}"
    );
}
