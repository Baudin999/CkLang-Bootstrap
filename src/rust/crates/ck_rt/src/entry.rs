//! The floor's C-ABI entry helper — the symbol a compiled CkLang binary hands
//! its result to.
//!
//! **F2 entry-point shape** (the `docs/impl/lowering/F2-cranelift-backend.md`
//! "Open: Entry point shape" item, resolved — see `01-cranelift-emit.md`): the
//! Cranelift backend emits the process `main` *itself*, so the platform C runtime
//! starts it with no startfile juggling. That compiled `main` computes the
//! program's `Int` result and tail-calls [`ck_rt_exit_code`] to turn it into the
//! process exit status. The floor is genuinely linked into every binary, while
//! `main` stays on the compiled side. Later slices grow this helper's body from
//! "translate the result" into "boot the root supervisor, spawn `Main`, run to
//! completion, return its status"; the entry stays here, only its body grows.
//!
//! **Why a helper rather than `ck_rt` owning `main`.** The `lib` artifact is linked
//! in-process by `ck_driver` / `ck_cktest`, whose test harnesses define their own
//! `main`; a `#[no_mangle] main` in the floor would collide at link time. A
//! uniquely-named export sidesteps the clash and still proves the static link.

// `unsafe_code` is `deny` crate-wide (Cargo.toml); this file is the one exception.
// The lone unsafe construct is the `#[unsafe(no_mangle)]` export *attribute* — an
// unsafe attribute because it asserts the symbol name is unique (it is: no other
// crate exports `ck_rt_exit_code`). There is no `unsafe { }` block, no FFI call,
// no raw pointer here; the body is pure value arithmetic.
#![allow(unsafe_code)]

/// Translate a CkLang program's `Int` result into a host process exit code.
///
/// The compiled binary's `main` (emitted by the Cranelift backend) calls this
/// with the program's final value; the return is the process's exit status. A
/// Unix process only reports the low byte, so the value is masked to `0..=255` —
/// F2's fixtures return `42` and `9`, well inside that range. The mask guarantees
/// the result fits an `i32`, so the conversion never actually fails.
#[unsafe(no_mangle)]
pub extern "C" fn ck_rt_exit_code(value: i64) -> i32 {
    i32::try_from(value & 0xff).unwrap_or(0)
}

/// The boot hook the compiled `main` calls *before* the program body (slice F4).
///
/// It emits exactly one stub `TestStarted` through the floor's
/// [`crate::emit_meta_event`] primitive — proving the meta channel is alive end
/// to end — then runs the env-gated streaming hold. The stub values are the
/// universal root [`crate::ActorId`]`(0)` and the test name `"main"`; real emit
/// call sites (`ActorSpawned`, `AssertEvaluated`, …) grow with later slices.
///
/// Like [`ck_rt_exit_code`], the export name is unique, so linking the floor's
/// rlib into the in-process test harnesses never clashes with their own `main`.
#[unsafe(no_mangle)]
pub extern "C" fn ck_rt_boot() {
    crate::emit_meta_event(&crate::MetaEvent::TestStarted {
        actor: crate::ActorId(0),
        test_name: "main".to_owned(),
    });
    crate::emit::hold_for_streaming_proof();
}

/// The floor entry an order-5a *actor* binary calls at boot: boot the root
/// supervisor, spawn the named actor as an `Ephemeral` child with a trivial
/// (no-op) behavior, run it to completion, and emit the lifecycle —
/// `ActorSpawned` (root) → `ActorSpawned` (child, parented to root) →
/// `ActorDespawned { Normal }` — through the F4 file wire
/// ([`crate::emit_meta_event`]). Returns the process exit code; always `0` at
/// order-5a, since the trivial behavior runs nothing that can fail.
///
/// `name_ptr` / `name_len` point at the actor's `kind` name — a UTF-8 byte slice
/// the Cranelift backend embedded as a read-only data symbol in the binary
/// (`ck_lower::codegen::emit_actor_object`). The lifecycle order and identities
/// come from [`crate::single_actor_lifecycle`] — the same sequence the in-memory
/// [`crate::Runtime`] produces — so the compiled file wire and the host-side
/// model can never drift. This replaces the F4 stub `TestStarted` boot emit for
/// *actor* binaries; a literal `fn main` binary still calls [`ck_rt_boot`].
///
/// Like [`ck_rt_exit_code`], the export name is unique, so linking the floor's
/// rlib into the in-process test harnesses never clashes with their own `main`.
#[unsafe(no_mangle)]
pub extern "C" fn ck_rt_run_actor(name_ptr: *const u8, name_len: usize) -> i32 {
    let name = if name_len == 0 {
        ""
    } else {
        // SAFETY: the Cranelift backend (`emit_actor_object`) passes the address
        // and byte length of a read-only data symbol it defined from a Rust
        // `&str`'s bytes — valid UTF-8, valid for `name_len` bytes, immutable,
        // and outliving this call. This is the crate's only `unsafe { }` block:
        // a single bounded, read-only slice materialization at the C-ABI
        // boundary — no writes, no aliasing, no further raw-pointer arithmetic.
        // `from_utf8` re-validates defensively, so the (by-construction
        // impossible) non-UTF-8 case degrades to an empty kind rather than UB.
        let bytes = unsafe { std::slice::from_raw_parts(name_ptr, name_len) };
        std::str::from_utf8(bytes).unwrap_or("")
    };
    for event in crate::single_actor_lifecycle(name) {
        crate::emit_meta_event(&event);
    }
    0
}
