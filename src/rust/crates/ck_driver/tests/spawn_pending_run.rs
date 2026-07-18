//! The **`<Actor>::spawn()` "spawn does not lower yet" gate**:
//! `tests/corpus/spawn_pending` is a real app whose `<Actor>::spawn()`
//! expression TYPE-CHECKS (it PARSES — `spawn` recognized by the `Spawn` token
//! after `::` — RESOLVES to the declared `Widget` actor, and synthesizes
//! `Actor<Widget>` with its zero arguments matched against `Widget`'s `spawn`
//! slot) but must FAIL AT COMPILE TIME with the honest spanned
//! [`LowerError::SpawnUnsupported`], because bringing an actor instance to life
//! (the spawn kernel) is the next slice.
//!
//! The `SendUnsupported` precedent: a construct the pass cannot lower is an
//! explicit error, never a silently-dropped statement — this test pins that a
//! spawn can neither run half-way nor vanish. No container needed: the failure
//! is the compile stage's. When the spawn lowering lands, this gate flips into
//! the real actor-birth gate and the app grows a genuine two-actor exchange.

use std::path::PathBuf;

#[test]
fn spawn_pending_app_reports_the_honest_spawn_lowering_error() {
    let app = repo_root()
        .join("tests")
        .join("corpus")
        .join("spawn_pending");
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let err = ck_driver::compile::compile_project_object(
        &app,
        &stdlib,
        ck_codegen::BackendOpt::default(),
    )
    .expect_err("a `<Actor>::spawn()` must NOT lower yet — the spawn kernel is the next slice");
    let msg = err.to_string();
    assert!(
        msg.contains("does not lower yet") && msg.contains("spawn"),
        "the failure must be the honest spawn lowering error, got:\n{msg}"
    );
    assert!(
        msg.contains("Actor<T>"),
        "the error names what the spawn already produces (`Actor<T>`), got:\n{msg}"
    );
}

/// The repo root, four parents above this crate's manifest dir
/// (`<repo>/src/rust/crates/ck_driver`).
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}
