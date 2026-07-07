//! The closed floor-intrinsic registry — the membership check behind the
//! `= intrinsic` body form (`docs/impl/stdlib-floor-gaps.md` §3).
//!
//! A function whose body is `= intrinsic` declares "my body is the floor, not
//! CkLang." Two crossing flavors share the one keyword: a Cranelift-op
//! intrinsic (`Memory::load` / `store` / `size_of` / `os_acquire` /
//! `handle_at`) and a native-leaf foreign call (`StdoutLog::info`,
//! `Time::now`). The **lowering target** the call resolves to (the Cranelift
//! op, or a Rust floor symbol such as `ck_rt_write_stdout`) is *not* named in
//! source: it is a swappable bootstrap detail self-hosting will replace, so it
//! lives here, keyed by the op's fully-qualified `Module::op` name. No `.ck`
//! source changes when the target does.
//!
//! This table is the front-end half: it answers only *"is this a known floor
//! op?"* (E0309 if not). The call → target lowering is the **codegen-side** half
//! of the seam and now lives in `ck_codegen`: the `intrinsic_target(module,
//! op) -> floor symbol` map (e.g. `StdoutLog::info` → `ck_rt_write_stdout`) plus
//! the driver-built `IntrinsicTargets` table that keys a resolved `FnId` to its
//! `(module, op)` name. `ck_lower` cannot depend on `ck_resolve`, so the two
//! halves are split across the crate boundary but share this one `Module::op`
//! key.
//!
//! The registry is **closed** and compiler-internal: it is not user-extensible
//! (a third party cannot add a floor op), matching the closed-surfaces stance.
//! Every entry is one stdlib op currently below CkLang; the list is the
//! grep-able floor surface in the compiler, the mirror of `grep intrinsic`
//! over the stdlib source.

// call-lowering seam (landed): this table owns only the *membership* check
// (E0309). The companion target map — `intrinsic_target(module, op) -> floor
// symbol` (e.g. `StdoutLog::info` → `ck_rt_write_stdout`) — lives in
// `ck_codegen`, NOT here: codegen owns the floor symbol so the target
// stays out of `.ck` source and swappable under self-hosting, and `ck_lower`
// cannot depend on `ck_resolve`. The driver bridges the two halves by passing
// codegen an `IntrinsicTargets` table (resolved `FnId` → this `(module, op)`
// key) built from the same `= intrinsic` scan this file's E0309 pass uses. Keep
// the two halves in lockstep on the `Module::op` key when adding a floor op.

/// Whether `Module::op` names a known floor intrinsic. Keyed by the pair so a
/// same-named op in two modules (`Buffer::freeze` vs `StringBuf::freeze`) is
/// distinct. Closed match, no runtime allocation.
#[must_use]
pub(crate) fn is_registered_intrinsic(module: &str, op: &str) -> bool {
    matches!(
        (module, op),
        // Memory.ck — the irreducible Cranelift-op / OS-call floor.
        ("Memory", "os_acquire" | "os_release" | "size_of" | "handle_at" | "load" | "store")
            // StdoutLog.ck — the six `Log` operations as native fd-1 leaves.
            | ("StdoutLog", "trace" | "debug" | "info" | "warn" | "error" | "fatal")
            // Sys.ck — the OS syscall leaves. `Sys::write(fd, data)` lowers to a
            // `write`(1) syscall via the freestanding trampoline (FS2, `docs/stdlib.md`
            // §3/§8); `openat`(257) + `write_bytes`(1) are FS6's meta-stream
            // leaves; `close`(3) is MA1.0's — the per-emit meta-stream fd is
            // closed after its writes; `clock_gettime`(228) + `nanosleep`(35)
            // are MA3b's time pair (the tick/park substrate — the `timespec`
            // in/out params are built and read back in PURE CkLang, so both
            // marshal pass-through). The codegen-side per-OS syscall NUMBER
            // lives in `ck_codegen::resolution::syscall_spec`, not here.
            | ("Sys", "write" | "openat" | "close" | "write_bytes" | "clock_gettime" | "nanosleep")
            // Time — the wall-clock op name, floor-owned. Since MA3b the live
            // Time.ck provides `now` as REAL CkLang over `Sys::clock_gettime`
            // (the StdoutLog precedent: a registered name whose live source is
            // ordinary CkLang, never `= intrinsic`).
            | ("Time", "now")
            // Supervisor.ck — the `FS7a`/`FS7b` special forms the LOWERING PASS
            // desugars (`ck_lower::lower::supervisor_lower`, the
            // Alloc→`Call(Arena::alloc)` precedent): `dispatch` → `CallIndirect`
            // on the behavior handle, `adopt` / `evict` → a store to the
            // current-arena cell, `raise_word` → a load of one raise-cell word
            // (the FS7b teardown reads the pending tag + the raise site). No
            // codegen target exists — a call surviving to codegen is an honest
            // error.
            | ("Supervisor", "dispatch" | "adopt" | "evict" | "raise_word")
            // Scheduler.ck — the MA3c-2b kernel-cycle special form the
            // LOWERING PASS desugars (`ck_lower::lower::scheduler_lower`,
            // the Supervisor::dispatch precedent): `cycle(ctx)` → a Floor-IR
            // loop head with NO bound guard around `Call(Scheduler::step)` +
            // the post-call raise check — the ONE sanctioned unbounded
            // back-edge (docs/decisions/decisions-scheduler-model.md · "The scheduler is an
            // actor"; ISA 22 → 23, deliberate). No codegen target exists — a
            // call surviving to codegen is an honest error.
            | ("Scheduler", "cycle")
            // Test.ck — the FS-test cell forms the LOWERING PASS desugars:
            // `arm` / `disarm` → stores to the two-word test cell
            // (`ck_test_cell`), `head` / `entries` → loads of its words.
            | ("Test", "arm" | "head" | "entries" | "disarm")
            // Bytes.ck — the String ABI-word selection leaves (MA1.5, the
            // `size_of` tier: pure word selection — a String is the two-word
            // `(ptr, len)` pair; `of_str` IS word 0, `str_len` word 1; the
            // codegen arms live in `ck_codegen::call::emit_machine_op`) +
            // the reserved `to_string` (no source yet).
            | ("Bytes", "of_str" | "str_len" | "to_string")
            // Capability transitions and below-CkLang text/byte primitives.
            | ("Buffer", "freeze")
            | ("StringBuf", "freeze" | "encode_utf8")
            | ("String", "bytes")
    )
}
