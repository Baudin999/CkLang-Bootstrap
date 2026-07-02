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
/// supervisor, spawn the named actor as an `Ephemeral` child, **run its `spawn`
/// behavior to completion**, and emit the lifecycle — `ActorSpawned` (root) →
/// `ActorSpawned` (child, parented to root) → `ActorDespawned { Normal }` —
/// through the F4 file wire ([`crate::emit_meta_event`]). Returns the process
/// exit code; `0` for a clean run.
///
/// `name_ptr` / `name_len` point at the actor's `kind` name — a UTF-8 byte slice
/// the Cranelift backend embedded as a read-only data symbol in the binary
/// (`ck_codegen::emit_actor_object`). `behavior` is the compiled `spawn`
/// body: a `Some` pointer to a codegen-emitted `extern "C"` function (no
/// arguments, no return — `ck_actor_behavior`) that runs the body for its
/// effects (e.g. an `StdoutLog::info` write), or `None` for a trivial (empty)
/// `spawn` (the order-5a no-op case). The behavior runs **between** the child's
/// `ActorSpawned` and `ActorDespawned`, so its effects land during the actor's
/// life — mirroring the in-memory [`crate::Runtime::spawn`], which likewise runs
/// its `Behavior` closure between the two events.
///
/// The lifecycle order and identities come from [`crate::single_actor_lifecycle`]
/// — the same sequence the in-memory [`crate::Runtime`] produces — so the
/// compiled file wire and the host-side model can never drift. The despawn is
/// emitted only *after* the behavior returns; the three events and their
/// contents are otherwise exactly as `single_actor_lifecycle` defines them. This
/// replaces the F4 stub `TestStarted` boot emit for *actor* binaries; a literal
/// `fn main` binary still calls [`ck_rt_boot`].
///
/// Like [`ck_rt_exit_code`], the export name is unique, so linking the floor's
/// rlib into the in-process test harnesses never clashes with their own `main`.
#[unsafe(no_mangle)]
pub extern "C" fn ck_rt_run_actor(
    name_ptr: *const u8,
    name_len: usize,
    behavior: Option<unsafe extern "C" fn()>,
) -> i32 {
    let name = if name_len == 0 {
        ""
    } else {
        // SAFETY: the Cranelift backend (`emit_actor_object`) passes the address
        // and byte length of a read-only data symbol it defined from a Rust
        // `&str`'s bytes — valid UTF-8, valid for `name_len` bytes, immutable,
        // and outliving this call. A bounded, read-only slice materialization at
        // the C-ABI boundary — no writes, no aliasing, no further raw-pointer
        // arithmetic. `from_utf8` re-validates defensively, so the
        // (by-construction impossible) non-UTF-8 case degrades to an empty kind
        // rather than UB.
        let bytes = unsafe { std::slice::from_raw_parts(name_ptr, name_len) };
        std::str::from_utf8(bytes).unwrap_or("")
    };
    // The exact 3-event lifecycle sequence, split around the behavior, plus the
    // two arena observations at despawn (slice M-start): emit the two
    // `ActorSpawned`s (root, then child), install the child's arena, run the
    // `spawn` body (which may bump-allocate through `ck_rt_alloc`), then emit the
    // child's `ActorDespawned`, followed by `ArenaHighWater` (the measured peak)
    // and `ArenaReclaimed` (once the arena is actually freed). The three lifecycle
    // events are unchanged and keep their positions; the arena events are appended.
    let [root_spawned, child_spawned, child_despawned] = crate::single_actor_lifecycle(name);
    let crate::MetaEvent::ActorSpawned { actor: child, .. } = &child_spawned else {
        unreachable!("single_actor_lifecycle's second event is the child ActorSpawned");
    };
    let child = *child;
    crate::emit_meta_event(&root_spawned);
    crate::emit_meta_event(&child_spawned);
    crate::arena::install();
    if let Some(behavior) = behavior {
        // SAFETY: `behavior` is a function pointer the Cranelift backend emitted
        // for this binary's `spawn` body (`ck_codegen` — the local
        // `ck_actor_behavior` symbol), passed by address through the C-ABI third
        // argument. It is an `extern "C" fn()` with no parameters and no return,
        // matching this `Option<unsafe extern "C" fn()>` type exactly, and is
        // valid for the duration of the process. Calling it runs the compiled
        // body for its effects; it returns normally (the order-5a happy path).
        unsafe { behavior() };
    }
    // LC10: a behavior whose raise propagated past every `trap` recorded its
    // crash through `ck_rt_actor_crash` before returning. Per the §0 lock the
    // crash is a VALID outcome — the supervisor observes it and the meta
    // stream records why: `ActorCrashed` (the reason) is emitted before the
    // despawn, whose reason flips to `Crashed`, and the run exits nonzero.
    let crash = PENDING_CRASH.with(|slot| slot.borrow_mut().take());
    // Read the peak while the arena is still alive, then despawn, reclaim the arena
    // wholesale, and report both. Reclaim happens strictly after the high-water
    // read and after the behavior that owns the allocations has returned.
    let bytes = arena_high_water_bytes();
    let exit = if let Some(c) = crash {
        crate::emit_meta_event(&crate::MetaEvent::ActorCrashed {
            actor: child,
            error: c.error,
            hint: c.hint,
            site: c.site,
        });
        crate::emit_meta_event(&crate::MetaEvent::ActorDespawned {
            actor: child,
            reason: crate::DespawnReason::Crashed,
        });
        CRASH_EXIT
    } else {
        crate::emit_meta_event(&child_despawned);
        0
    };
    crate::emit_meta_event(&crate::MetaEvent::ArenaHighWater {
        actor: child,
        bytes,
    });
    crate::arena::reclaim();
    crate::emit_meta_event(&crate::MetaEvent::ArenaReclaimed { actor: child });
    exit
}

/// The floor's stdout native-leaf: write a byte buffer verbatim to fd 1.
///
/// This is the one irreducible floor instruction the program substrate's
/// stdout I/O bottoms out in — the Rust implementation of the crossing
/// intrinsic for the bootstrap (`docs/runtime.md`: the floor's I/O leaves are
/// Rust today, reached by FFI; only the bottom instruction swaps language when
/// the floor self-hosts). A `StdoutLog::info` call will eventually lower to a
/// call of *this* symbol; that call-lowering is a **later slice** — this slice
/// adds the primitive alone and wires no CkLang surface, provider, or effect to
/// it.
///
/// `ptr` / `len` describe a UTF-8 (by construction) byte buffer the caller owns;
/// the bytes are written exactly as given — **no newline is appended**. The
/// write is flushed so a short-lived binary's output is not lost at exit. The
/// byte-writing logic lives in the testable [`write_bytes`] helper; this export
/// only materializes the slice and points it at stdout.
///
/// Best-effort, like [`crate::emit_meta_event`]: a failed stdout write has
/// nowhere to go through a `()`-returning C-ABI entry, so its outcome is
/// deliberately dropped rather than crashing the program.
///
/// Like [`ck_rt_exit_code`], the export name is unique, so linking the floor's
/// rlib into the in-process test harnesses never clashes with their own `main`.
/// One recorded unhandled-raise crash (LC10): the raised payload's type name,
/// the mandatory hint, and the raise site — the fields
/// [`crate::MetaEvent::ActorCrashed`] carries. Recorded by
/// [`ck_rt_actor_crash`] (the boundary upcall the compiled behavior emits) and
/// consumed by [`ck_rt_run_actor`], which owns the lifecycle emit order.
struct PendingCrash {
    error: String,
    hint: String,
    site: ck_span::Span,
}

std::thread_local! {
    /// The behavior's recorded crash, if any — set by [`ck_rt_actor_crash`],
    /// taken by [`ck_rt_run_actor`] after the behavior returns. Thread-local
    /// like the arena: one actor runs per thread in the order-5a floor.
    static PENDING_CRASH: std::cell::RefCell<Option<PendingCrash>> =
        const { std::cell::RefCell::new(None) };
}

/// The process exit code an unhandled raise terminates with — kept in sync
/// with `ck_codegen::raise::CRASH_EXIT` (the freestanding boundary uses the
/// same value, so `fn main` and actor crashes report identically).
const CRASH_EXIT: i32 = 101;

/// Materialize one `(ptr, len)` C-ABI string pair, defensively (a non-UTF-8 or
/// empty pair degrades to `""` rather than UB — mirroring [`ck_rt_run_actor`]).
fn crash_str(ptr: *const u8, len: usize) -> String {
    if len == 0 || ptr.is_null() {
        return String::new();
    }
    // SAFETY: the compiled boundary check (`ck_codegen::raise`) passes the
    // `(ptr, len)` words the raise site stored into the raise cell — the
    // address/length of a read-only data symbol (the type name) or a program
    // `String` value (the hint), valid for `len` bytes and outliving this
    // call. Bounded read-only slice materialization at the C-ABI boundary;
    // the bytes are copied into an owned `String` immediately (the backing
    // arena is reclaimed later in the lifecycle).
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    String::from_utf8_lossy(bytes).into_owned()
}

/// Build the raise site span from the cell's three span words.
fn crash_site(file: u64, start: u64, end: u64) -> ck_span::Span {
    let clamp = |v: u64| u32::try_from(v).unwrap_or(u32::MAX);
    ck_span::Span::new(
        ck_span::FileId(clamp(file)),
        ck_span::BytePos(clamp(start)),
        ck_span::BytePos(clamp(end).max(clamp(start))),
    )
}

/// The actor-boundary crash upcall (LC10): the compiled behavior calls this
/// when a raise propagated past every `trap` — it **records** the crash;
/// [`ck_rt_run_actor`] (which owns the lifecycle emit order) turns the record
/// into `ActorCrashed` + `ActorDespawned { Crashed }` + a nonzero exit. The
/// seven arguments are the raise cell's report words
/// (`ck_lower::raise_cell`).
///
/// Like [`ck_rt_exit_code`], the export name is unique.
#[unsafe(no_mangle)]
pub extern "C" fn ck_rt_actor_crash(
    err_ptr: *const u8,
    err_len: usize,
    hint_ptr: *const u8,
    hint_len: usize,
    span_file: u64,
    span_start: u64,
    span_end: u64,
) {
    let crash = PendingCrash {
        error: crash_str(err_ptr, err_len),
        hint: crash_str(hint_ptr, hint_len),
        site: crash_site(span_file, span_start, span_end),
    };
    PENDING_CRASH.with(|slot| *slot.borrow_mut() = Some(crash));
}

/// The bare-`fn main` crash boundary (LC10, libc-floor link): emit the
/// [`crate::MetaEvent::ActorCrashed`] for the root pseudo-actor
/// ([`crate::ActorId`]`(0)` — a `fn main` program has no spawned child) and
/// return the crash exit code. The compiled `main` returns this value as the
/// process status, so an unhandled raise is never a silent exit 0.
///
/// Like [`ck_rt_exit_code`], the export name is unique.
#[unsafe(no_mangle)]
pub extern "C" fn ck_rt_main_crash(
    err_ptr: *const u8,
    err_len: usize,
    hint_ptr: *const u8,
    hint_len: usize,
    span_file: u64,
    span_start: u64,
    span_end: u64,
) -> i32 {
    crate::emit_meta_event(&crate::MetaEvent::ActorCrashed {
        actor: crate::ActorId(0),
        error: crash_str(err_ptr, err_len),
        hint: crash_str(hint_ptr, hint_len),
        site: crash_site(span_file, span_start, span_end),
    });
    CRASH_EXIT
}

#[unsafe(no_mangle)]
pub extern "C" fn ck_rt_write_stdout(ptr: *const u8, len: usize) {
    if len == 0 {
        return;
    }
    // SAFETY: the call-lowering that targets this symbol (a later slice) passes
    // the address and byte length of a buffer the program owns — valid for
    // `len` bytes, immutable for the duration of the call, properly aligned
    // (`u8` has alignment 1), and outliving this call. The `len == 0` early-out
    // above means a slice is never formed from a possibly-null/dangling pointer
    // for an empty write. Mirroring `ck_rt_run_actor`, this is a single bounded,
    // read-only slice materialization at the C-ABI boundary — no writes through
    // the pointer, no aliasing, no further raw-pointer arithmetic.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    // `drop` names the intent: the write is best-effort and its outcome is
    // deliberately unobserved (see the doc comment) — a `()`-returning floor
    // leaf has no channel to report a stdout failure on.
    drop(write_bytes(std::io::stdout().lock(), bytes));
}

/// The floor's dynamic-allocation leaf — the one symbol the program substrate
/// bottoms out in when it must materialize a value at runtime.
///
/// Codegen composes this with `memcpy` to build values (String concatenation
/// today; records and collections reuse the *same* leaf later — there is no
/// operation-specific allocator). It returns a block valid for `n` bytes,
/// byte-aligned (a `String`/byte buffer needs no stronger alignment), or null on
/// allocation failure.
///
/// **Arena-backed (slice M-start).** The backing is the running actor's
/// [`crate::arena`] bump region: [`ck_rt_run_actor`] installs a fresh arena
/// before the behavior runs and reclaims it wholesale at despawn, so allocations a
/// behavior makes live exactly as long as the actor and are freed in one drop — no
/// per-object `free`, no leak across a spawn/death cycle
/// (`docs/impl/memory-model/M1-arena-substrate.md`). The C-ABI signature is
/// unchanged from the pre-arena host-`malloc` leaf, so codegen (the S2 concat
/// path) is untouched — only the backing swapped. Outside an actor (a bare
/// `fn main` binary, not yet arena-backed) the arena module falls back to the host
/// allocator; a later slice gives that path an arena too.
///
/// Like [`ck_rt_exit_code`], the export name is unique, so linking the floor's
/// rlib into the in-process test harnesses never clashes with their own `main`.
#[unsafe(no_mangle)]
pub extern "C" fn ck_rt_alloc(n: usize) -> *mut u8 {
    crate::arena::alloc(n)
}

/// The current actor's arena peak, as the `u64` the `ArenaHighWater` wire field
/// carries. A footprint larger than `u64` (impossible on any real host) saturates
/// rather than wrapping — the value stays a monotone, honest upper bound.
fn arena_high_water_bytes() -> u64 {
    u64::try_from(crate::arena::high_water()).unwrap_or(u64::MAX)
}

/// Write `bytes` to `writer` verbatim and flush — the byte-writing core of
/// [`ck_rt_write_stdout`], factored out so it is unit-testable against an
/// in-memory `Vec<u8>` or a temp-file fd without capturing the process's real
/// stdout. Writes exactly the bytes given (no added newline) and flushes so the
/// caller can rely on the bytes having left the writer's buffer on return.
fn write_bytes(mut writer: impl std::io::Write, bytes: &[u8]) -> std::io::Result<()> {
    writer.write_all(bytes)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::{ck_rt_alloc, write_bytes};

    #[test]
    fn ck_rt_alloc_returns_a_writable_block_of_the_requested_size() {
        let src: &[u8] = b"greeter!";
        let n = src.len();
        let ptr = ck_rt_alloc(n);
        assert!(
            !ptr.is_null(),
            "the interim allocator must not return null here"
        );
        // SAFETY: `ck_rt_alloc(n)` returned a non-null block valid for `n` bytes
        // (asserted above), owned solely here; writing then reading back every
        // byte exercises that the block is real and writable. It is never freed —
        // host-alloc-until-exit is this era's contract (see the fn's doc).
        unsafe {
            for (i, &b) in src.iter().enumerate() {
                ptr.add(i).write(b);
            }
            let back = std::slice::from_raw_parts(ptr, n);
            assert_eq!(back, src, "the block round-trips exactly the written bytes");
        }
    }

    #[test]
    fn ck_rt_alloc_of_zero_still_yields_a_valid_nonnull_pointer() {
        // A zero-length concat result still needs a real destination for the
        // caller's zero-byte `memcpy`; the leaf rounds up to one byte.
        let ptr = ck_rt_alloc(0);
        assert!(
            !ptr.is_null(),
            "a zero-size request still returns a valid pointer"
        );
    }

    #[test]
    fn write_bytes_writes_exactly_the_input_with_no_trailing_newline() {
        let mut sink: Vec<u8> = Vec::new();
        let input = b"hello, world";

        write_bytes(&mut sink, input).expect("an in-memory write cannot fail");

        // Exact bytes, exact length, and crucially no stray newline appended.
        assert_eq!(sink.as_slice(), input);
        assert_eq!(sink.len(), input.len());
        assert!(!sink.ends_with(b"\n"));
    }

    #[test]
    fn write_bytes_through_a_real_fd_round_trips_the_exact_bytes() {
        // Exercise the real-fd path the C-ABI export uses: a `File` is a genuine
        // OS file descriptor (unlike the in-memory `Vec`), so this proves the
        // flush actually lands the bytes that a temp-file read reads back.
        let mut path = std::env::temp_dir();
        path.push(format!(
            "ck_rt_write_stdout_realfd_{}.bytes",
            std::process::id()
        ));

        let input = b"hello, world";
        {
            let file = std::fs::File::create(&path).expect("create temp file");
            write_bytes(file, input).expect("a temp-file fd write cannot fail");
        }
        let read_back = std::fs::read(&path).expect("read the temp file back");
        drop(std::fs::remove_file(&path));

        assert_eq!(read_back.as_slice(), input);
        assert_eq!(read_back.len(), input.len());
        assert!(!read_back.ends_with(b"\n"));
    }
}
