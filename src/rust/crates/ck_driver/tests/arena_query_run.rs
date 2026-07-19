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
//! - **greeter** — `spawn { greet("world") }` where `greet` logs `"Hi, " ++ name`:
//!   post-Operators-B2 the concat is a `Call(Concat::concat)` whose body allocates
//!   via `Alloc::os_acquire` (a fresh mmap, off-arena) until `FS7a` dispatch-scoped
//!   allocation retargets it (debt, 2026-07-19). A bare call is not a frame
//!   allocation (the callee's frame rides the call chain; `os_acquire` is not the
//!   counted `Arena::alloc`), so greet's frame contributes nothing — the actor is
//!   **fully bounded, 0 arena bytes**, the static twin of the runtime
//!   `ArenaHighWater = 0`.

use std::path::PathBuf;

use ck_driver::compile::actor_arena_size;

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
    repo_root().join("tests").join("corpus").join("stdlib")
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
fn greeter_string_concat_is_off_arena_so_the_arena_is_bounded() {
    // greeter's reachable `greet` body concatenates a `String` with `++` — post
    // Operators-B2 a `Call(Concat::concat)` whose body allocates via
    // `Alloc::os_acquire` (a fresh mmap, off-arena) until FS7a dispatch-scoped
    // allocation retargets it (debt, 2026-07-19). A bare call is not a frame
    // allocation (the callee's frame rides the call chain; `os_acquire` is not the
    // counted `Arena::alloc`), so greet's frame sizes to nothing: the arena is
    // fully bounded 0 — the static twin of the runtime `ArenaHighWater = 0`.
    let arena = actor_arena_size(&corpus("greeter"), &stdlib())
        .expect("greeter actor sizes without a front-end error");
    assert!(
        arena.is_bounded(),
        "the concat is off-arena, so greeter's arena has no unbounded component: {:?}",
        arena.unbounded
    );
    assert_eq!(
        arena.bounded_bytes(),
        0,
        "greet's `++` is a bare call to Concat::concat (off-arena), so no frame allocation is sized"
    );
    assert_eq!(
        arena.call_stack.frame_bytes, 0,
        "greet's frame carries no counted arena allocation (the concat left the arena)"
    );
    assert!(
        arena.unbounded.is_empty(),
        "no unbounded arena component (the os_acquire content is off-arena): {:?}",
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
