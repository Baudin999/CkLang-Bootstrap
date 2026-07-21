//! The **state-as-record SIZE** gate (owner, 2026-07-21: "zero difference
//! between `let x: u8 = 1` and `state { x: u8 }`"; `actor_size = header +
//! sizeof(state record) + …`). An actor's `state { }` block is an ordinary
//! record, so its size is the Σ of its fields' sizes by the ONE generic
//! record-layout law (`ck_types::arena_size` · `walk_record`) — never a
//! state-specific sizing, never a fabricated/zero number.
//!
//! `ck_driver::compile::actor_arena_size` is pure static analysis: it loads the
//! app closure, finds the entry actor, and sizes its `state` region as a record.
//! No container run, no binary — so this is not `#[ignore]`d and needs no Docker.

use std::path::PathBuf;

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

fn corpus(name: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(name)
}

fn stdlib() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
}

/// The entry actor's `state { acc: Int, seen: Int }` block sizes to exactly two
/// 8-byte words — 16 bytes — computed as a record (Σ of the field sizes), fully
/// bounded, with no call-stack / mailbox term this slice.
#[test]
fn actor_state_block_sizes_as_a_record() {
    let size = ck_driver::compile::actor_arena_size(&corpus("actor_state_size"), &stdlib())
        .expect("the entry actor sizes");

    assert_eq!(
        size.state_bytes, 16,
        "two `Int` state fields ⇒ 16-byte state region (Σ of 8-byte words), got {size:?}"
    );
    assert!(
        size.is_bounded(),
        "an all-`Int` state record is fully bounded, got {:?}",
        size.unbounded
    );
    // The state region IS the whole calculable footprint this slice (call-stack
    // and mailbox terms are 0 until the transient/`send` analysis lands).
    assert_eq!(
        size.bounded_bytes(),
        16,
        "the bounded total is the state region alone, got {size:?}"
    );
    assert_eq!(size.call_stack.bytes(), 0, "no call-stack term this slice");
    assert_eq!(size.mailbox.bytes(), 0, "no mailbox term this slice");
}

/// A bare-`String` state field is honestly reported **unbounded** (its 16-byte
/// `(pos, len)` handle is bounded, but the character content is not) — never
/// given a fabricated size. Proves the record-layout law's honesty record flows
/// through the actor-size query unchanged.
#[test]
fn unbounded_state_field_reports_unbounded_not_a_guess() {
    let dir = std::env::temp_dir().join(format!("ck-state-unbounded-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    std::fs::write(
        dir.join("project.ck"),
        "mod Project\n\nconst name: String = \"ck_state_unbounded\"\nconst deps: List<String> = []\n",
    )
    .expect("write project.ck");
    std::fs::write(
        dir.join("Main.ck"),
        "mod Main\n\nactor Main {\n  state {\n    label: String = \"\",\n  }\n\n  fn spawn() -> Unit {}\n\n  test {}\n}\n",
    )
    .expect("write Main.ck");

    let size =
        ck_driver::compile::actor_arena_size(&dir, &stdlib()).expect("the entry actor sizes");
    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        !size.is_bounded(),
        "a bare-`String` state field makes the actor unbounded, got {size:?}"
    );
    assert_eq!(
        size.state_bytes, 16,
        "the `(pos, len)` handle stays counted (16 bytes), got {size:?}"
    );
}

/// The query is honest when the app declares no actor: it errors rather than
/// fabricating a size.
#[test]
fn no_actor_is_an_honest_error() {
    let err = ck_driver::compile::actor_arena_size(&non_actor_app(), &stdlib());
    assert!(err.is_err(), "an app with no actor cannot be sized");
}

/// A throwaway app directory whose only module is a `fn main` (no actor).
fn non_actor_app() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ck-no-actor-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(
        dir.join("project.ck"),
        "mod Project\n\nconst name: String = \"ck_no_actor\"\nconst deps: List<String> = []\n",
    );
    let _ = std::fs::write(dir.join("Main.ck"), "mod Main\n\nfn main() -> Int { 0 }\n");
    dir
}
