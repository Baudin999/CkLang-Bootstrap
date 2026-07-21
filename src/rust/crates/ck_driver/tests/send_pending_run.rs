//! The **`send` actor-runtime-removed gate** (`plan.md` row 14b's second half):
//! `tests/corpus/send_pending` is a real app whose `send` TYPE-CHECKS (the
//! message is in the target actor's receive set — `MA2c`'s E0736 check passes)
//! but must FAIL AT COMPILE TIME with the honest `ActorRuntimeRemoved` gate:
//! the Rust actor back-end was ripped out (delete-first slice), so any app
//! declaring an `actor` no longer compiles to a runnable binary — the transport
//! is being re-expressed in CkLang. When the CkLang runtime lands, this gate
//! flips back into the real enqueue/dequeue gate.

use std::path::PathBuf;

#[test]
fn send_pending_app_reports_the_honest_send_lowering_error() {
    let app = repo_root()
        .join("tests")
        .join("corpus")
        .join("send_pending");
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    let err = ck_driver::compile::compile_project_object(
        &app,
        &stdlib,
        ck_codegen::BackendOpt::default(),
    )
    .expect_err("an app whose `spawn` body sends must NOT compile to a runnable binary");
    let msg = err.to_string();
    // Since the spawn-kernel slice, an actor app compiles past the entry (the
    // slot-fn law runs its `spawn` body); the honest failure is now the REAL
    // `SendUnsupported` lowering error the `.send` reaches — the Mailbox
    // transport (MA3) is still the next slice — not the removed runtime gate.
    assert!(
        msg.contains("does not lower yet") && msg.contains("`send`"),
        "the failure must be the honest `send` lowering error, got:\n{msg}"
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
