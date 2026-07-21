//! The **`<Actor>::spawn()` actor-runtime-removed gate**:
//! `tests/corpus/spawn_pending` is a real app whose `<Actor>::spawn()`
//! expression TYPE-CHECKS (it PARSES — `spawn` recognized by the `Spawn` token
//! after `::` — RESOLVES to the declared `Widget` actor, and synthesizes
//! `Actor<Widget>`) but must FAIL AT COMPILE TIME with the honest
//! `ActorRuntimeRemoved` gate: the Rust actor back-end was ripped out
//! (delete-first slice), so any app declaring an `actor` no longer compiles to
//! a runnable binary — the lifecycle is being re-expressed in CkLang. When the
//! CkLang actor runtime lands, this gate flips back into the real spawn gate.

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
    .expect_err("an app declaring an `actor` must NOT compile to a runnable binary");
    let msg = err.to_string();
    assert!(
        msg.contains("actor/test runtime is being re-expressed in CkLang"),
        "the failure must be the honest actor-runtime-removed gate, got:\n{msg}"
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
