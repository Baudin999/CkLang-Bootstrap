//! The **`MA2c` "send does not lower yet" gate** (`plan.md` row 14b's second
//! half): `tests/corpus/send_pending` is a real app whose `send` TYPE-CHECKS
//! (the message is in the target actor's receive set — `MA2c`'s E0736 check
//! passes) but must FAIL AT COMPILE TIME with the honest spanned
//! [`LowerError::SendUnsupported`], because the transport a send enqueues onto
//! (the CkLang `Mailbox.ck` + `Scheduler.ck` floor) is MA3's slice.
//!
//! The `LoopUnsupported` precedent: a construct the pass cannot lower is an
//! explicit error, never a silently-dropped statement — this test pins that a
//! send can neither run half-way nor vanish. No container needed: the failure
//! is the compile stage's. When MA3 lands the send lowering, this gate flips
//! into the real enqueue/dequeue gate and the app grows a genuine exchange.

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
    .expect_err("MA2c: a send must NOT lower yet — MA3 owns the transport");
    let msg = err.to_string();
    assert!(
        msg.contains("does not lower yet") && msg.contains("send"),
        "the failure must be the honest MA2c send error, got:\n{msg}"
    );
    assert!(
        msg.contains("MA3"),
        "the error names the slice that closes it (MA3), got:\n{msg}"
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
