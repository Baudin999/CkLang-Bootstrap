//! The **`<Actor>::spawn()` slot-call compiles** gate:
//! `tests/corpus/spawn_pending` is a real app whose `Main` `spawn` body calls
//! `Widget::spawn()` — a **same-module actor slot call**. Since the spawn-kernel
//! slice, `spawn` is de-keyworded and an actor's slots are ordinary fns (the
//! slot-fn law), so `Widget::spawn()` is an ordinary static call that RESOLVES
//! to the slot's minted `FnId` and LOWERS to a direct call — no `SpawnExpr`, no
//! `SpawnUnsupported` error. The app therefore compiles to a runnable object.
//! (This was the actor-runtime-removed gate before the spawn-kernel slice.)

use std::path::PathBuf;

#[test]
fn spawn_pending_app_compiles_via_the_slot_fn_law() {
    let app = repo_root()
        .join("tests")
        .join("corpus")
        .join("spawn_pending");
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let object = ck_driver::compile::compile_project_object(
        &app,
        &stdlib,
        ck_codegen::BackendOpt::default(),
    )
    .expect("`Widget::spawn()` is a same-module slot call — the slot-fn law lowers it");
    assert!(
        object.starts_with(&[0x7f, b'E', b'L', b'F']),
        "the app compiles to an ELF object (the slot call lowered to a direct call)"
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
