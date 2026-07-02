//! FS5.1 — the **per-actor arena-size query** against the real corpus actors.
//!
//! `ck_driver::compile::actor_arena_size` is pure static analysis (no binary run,
//! no Docker): it loads a corpus app's closure, finds the entry `actor`, and
//! assembles its arena size from the locked model `state + call stack + mailbox`.
//! These tests pin the **honest** result for two real apps:
//!
//! - **helloWorld** — `spawn { Log::info("hello, world") }`: the only value is a
//!   `String` *literal* (read-only data, not an arena allocation) and there are
//!   no user-fn callees, so the actor is **fully bounded, 0 arena bytes**. A
//!   literal is not an allocation — the honest answer is "nothing to size".
//! - **greeter** — `spawn { greet("world") }` where `greet` logs `"Hi, " + name`:
//!   the `String` concatenation is an arena allocation the **typed** run path
//!   (LC1) sizes from its real type — the bounded 16-byte `(ptr, len)` handle in
//!   `greet`'s frame — **plus** an unbounded `StringContent` component (the
//!   honest "this uses a bare `String`" result), tagged under the `stack` region.

use std::path::PathBuf;

use ck_driver::compile::actor_arena_size;
use ck_types::UnboundedReason;

/// The repo root, reached from this crate's manifest dir
/// (`<repo>/src/rust/crates/ck_driver`).
fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

fn corpus(app: &str) -> PathBuf {
    repo_root().join("tests").join("corpus").join(app)
}

fn stdlib() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib_old")
}

#[test]
fn hello_world_is_fully_bounded_zero_bytes() {
    // A string LITERAL is `.rodata`, not an arena allocation, and there are no
    // callees — so the honest arena size is a fully-bounded zero.
    let arena = actor_arena_size(&corpus("helloWorld"), &stdlib())
        .expect("helloWorld actor sizes without a front-end error");
    assert!(
        arena.is_bounded(),
        "helloWorld allocates nothing into the arena: {:?}",
        arena.unbounded
    );
    assert_eq!(arena.bounded_bytes(), 0, "no state, no stack, no mailbox");
    assert_eq!(arena.state_bytes, 0);
    assert_eq!(arena.call_stack.frame_bytes, 0);
    assert_eq!(arena.call_stack.recursion_depth, 1, "no recursion (FS5.1)");
    assert_eq!(arena.mailbox.bytes(), 0, "no `send` in the front-end");
}

#[test]
fn greeter_reports_its_bare_string_concat_as_unbounded() {
    // greeter's reachable `greet` body concatenates a `String` — an arena
    // allocation the typed run path (LC1) sizes from its real `String` type.
    // The honest result: the bounded 16-byte handle plus an unbounded
    // `StringContent` component (never a fabricated content size).
    let arena = actor_arena_size(&corpus("greeter"), &stdlib())
        .expect("greeter actor sizes without a front-end error");
    assert!(
        !arena.is_bounded(),
        "greeter uses a bare `String` concat, so it must report unbounded"
    );
    assert_eq!(
        arena.bounded_bytes(),
        16,
        "the concat's `(ptr, len)` String handle is the one bounded stack allocation"
    );
    assert_eq!(
        arena.call_stack.frame_bytes, 16,
        "the handle sits in `greet`'s frame on the call-stack region"
    );
    // The unbounded component lives on the call stack (inside `greet`'s frame),
    // so its region-tagged path starts with `stack`.
    assert!(
        arena.unbounded.iter().any(|c| c.path.starts_with("stack")),
        "the unbounded concat is on the call stack: {:?}",
        arena.unbounded
    );
    // The concat HAS a computed type now (LC1), so the reason is the
    // type-derived `StringContent` — and the pre-LC1 `UntypedAllocation`
    // fallback must NOT appear (the LC1 gate).
    assert!(
        arena
            .unbounded
            .iter()
            .any(|c| c.reason == UnboundedReason::StringContent),
        "the concat's content is reported as bare String content: {:?}",
        arena.unbounded
    );
    assert!(
        arena
            .unbounded
            .iter()
            .all(|c| c.reason != UnboundedReason::UntypedAllocation),
        "a typed corpus app reports no UntypedAllocation: {:?}",
        arena.unbounded
    );
}

#[test]
fn greeter_recursion_depth_and_mailbox_are_the_fs51_defaults() {
    // Even for a real actor, recursion depth is 1 (FS5.2 owns `fn rec<N>`) and
    // the mailbox is 0 (no `send`) — the documented FS5.1 factor defaults.
    let arena = actor_arena_size(&corpus("greeter"), &stdlib()).expect("greeter sizes");
    assert_eq!(arena.call_stack.recursion_depth, 1);
    assert_eq!(arena.mailbox.max_messages, 0);
    assert_eq!(arena.mailbox.message_size, 0);
}
