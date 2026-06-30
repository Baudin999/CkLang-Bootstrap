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
//! op?"* (E0309 if not). The call → target lowering is a later, codegen-side
//! concern — see the `todo:` at the lowering seam noted in the slice report.
//!
//! The registry is **closed** and compiler-internal: it is not user-extensible
//! (a third party cannot add a floor op), matching the closed-surfaces stance.
//! Every entry is one stdlib op currently below CkLang; the list is the
//! grep-able floor surface in the compiler, the mirror of `grep intrinsic`
//! over the stdlib source.

// todo(call-lowering seam): this slice lands only the *membership* check
// (E0309). The companion `intrinsic_target(module, op) -> FloorSymbol` — the
// map from a registered op to its Cranelift op / Rust floor symbol (e.g.
// `StdoutLog::info` → `ck_rt_write_stdout`) — is NOT here yet: string-value
// lowering and the Rust floor write primitive have not landed. When the
// Floor IR / codegen path can emit a foreign call, add the target lookup here
// (keyed by the same `Module::op` pair) so the lowering target stays out of
// `.ck` source and swappable under self-hosting.

/// Whether `Module::op` names a known floor intrinsic. Keyed by the pair so a
/// same-named op in two modules (`Buffer::freeze` vs `StringBuf::freeze`) is
/// distinct. Closed match, no runtime allocation.
#[must_use]
pub(crate) fn is_registered_intrinsic(module: &str, op: &str) -> bool {
    matches!(
        (module, op),
        // Memory.ck — the irreducible Cranelift-op / OS-call floor.
        ("Memory", "os_acquire" | "size_of" | "handle_at" | "load" | "store")
            // StdoutLog.ck — the six `Log` operations as native fd-1 leaves.
            | ("StdoutLog", "trace" | "debug" | "info" | "warn" | "error" | "fatal")
            // Time — the wall-clock native leaf (no `.ck` source yet; registered
            // ahead of it so the op name is reserved as a floor leaf).
            | ("Time", "now")
            // Capability transitions and below-CkLang text/byte primitives.
            | ("Buffer", "freeze")
            | ("StringBuf", "freeze" | "encode_utf8")
            | ("Bytes", "to_string")
            | ("String", "bytes")
    )
}
