//! The compile-time **resolution maps** codegen consumes — split out of the
//! codegen root to keep it under the file-LoC cap (R3).
//!
//! The driver settles every call's target *before* codegen (`ck_lower` must not
//! depend on `ck_resolve`), then hands the decisions down as these three maps:
//! [`IntrinsicTargets`] (which callees are floor intrinsics + their `(module,
//! op)` names), [`OpDispatch`] (which provider `fn` an interface op dispatches
//! to), and [`AssertOps`] (the ambient `Assert::*` soft-ops codegen lowers
//! directly). Codegen only *reads* them; it never picks a provider.

use std::collections::HashMap;

use ck_hir::{FnId, OpId, TypeId};

/// The driver-built half of the call-lowering seam: which resolved [`FnId`]s are
/// floor intrinsics, and the fully-qualified `(module, op)` name of each.
///
/// `ck_lower` cannot depend on `ck_resolve` (where the `= intrinsic` membership
/// registry lives), so the driver — which holds both the resolved bodies and the
/// `= intrinsic` syntactic marker — passes this table down. Codegen then maps the
/// `(module, op)` pair to the floor symbol via [`intrinsic_target`], keeping the
/// floor target name out of `.ck` source and swappable under self-hosting. The
/// intrinsic-ness of a call thus comes from the callee fn's registered identity,
/// never from string-matching the call site.
#[derive(Debug, Default, Clone)]
pub struct IntrinsicTargets {
    by_fn: HashMap<FnId, (String, String)>,
}

impl IntrinsicTargets {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record that `fn_id`'s body is the floor intrinsic `module::op`.
    pub fn insert(&mut self, fn_id: FnId, module: String, op: String) {
        self.by_fn.insert(fn_id, (module, op));
    }

    /// Whether `fn_id` is a registered floor intrinsic. The driver's user-fn
    /// discovery uses this to tell an intrinsic callee (a floor leaf) from a
    /// user-defined callee (a function to lower and emit).
    #[must_use]
    pub fn contains(&self, fn_id: FnId) -> bool {
        self.by_fn.contains_key(&fn_id)
    }

    /// The `(module, op)` qualified name of an intrinsic fn, if `fn_id` is one.
    #[must_use]
    pub(super) fn lookup(&self, fn_id: FnId) -> Option<(&str, &str)> {
        self.by_fn
            .get(&fn_id)
            .map(|(m, o)| (m.as_str(), o.as_str()))
    }
}

/// Map a registered floor intrinsic's `(module, op)` qualified name to the floor
/// symbol the call lowers to. This is the codegen-side target map the
/// `ck_resolve::intrinsics` registry's `todo(call-lowering seam)` referred to —
/// it lives here, not in `.ck` source, so self-hosting can swap the target with
/// no surface change. `StdoutLog`'s six `Log` operations are all fd-1 writes, so
/// every one lowers to the floor's `ck_rt_write_stdout` leaf.
pub(super) fn intrinsic_target(module: &str, op: &str) -> Option<&'static str> {
    match (module, op) {
        ("StdoutLog", "trace" | "debug" | "info" | "warn" | "error" | "fatal") => {
            Some("ck_rt_write_stdout")
        }
        _ => None,
    }
}

/// A **syscall leaf**'s per-OS target (`stdlib.md` §2/§3): the Linux x86-64
/// syscall *number* the intrinsic lowers to. This is the OTHER leaf kind from
/// [`intrinsic_target`]'s `ck_rt` symbols — a syscall leaf does not resolve to a
/// linked symbol; codegen marshals its arguments and emits `call ck_syscall(nr,
/// a1..a6)` to the hand-asm trampoline (`crt/ck_start.s`), which holds the sole
/// `syscall` instruction. The struct carries only `nr` today; later slices
/// (`mmap`/`munmap`/`clock_gettime`) extend it with any per-op marshalling notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SyscallSpec {
    /// The Linux x86-64 syscall entry number (loaded into `rax` by the
    /// trampoline). `Sys::write` → `1`.
    pub nr: i64,
}

/// The per-OS syscall table (Linux x86-64): a registered floor intrinsic's
/// `(module, op)` name → its [`SyscallSpec`]. Keyed by the same `(module, op)`
/// pair [`intrinsic_target`] uses, so a syscall leaf's identity comes from the
/// callee fn's registered name (the `ck_resolve` intrinsics registry), never from
/// string-matching the call site. `Sys::write` maps to `write`(1); the freestanding
/// path (`super::freestanding`) reads this to emit `ck_syscall(1, fd, ptr, len)`.
/// Linux-only by design (`stdlib.md` §6.5); a non-Linux target would add its own
/// table.
pub(super) fn syscall_spec(module: &str, op: &str) -> Option<SyscallSpec> {
    match (module, op) {
        ("Sys", "write") => Some(SyscallSpec { nr: 1 }),
        _ => None,
    }
}

/// The driver-built **compile-time DI** map: which effect operation [`OpId`] each
/// interface call (`Log::info(…)` → `Resolution::Op`) dispatches to, as the
/// provider's implementing [`FnId`].
///
/// A *concrete* provider call (`StdoutLog::info(…)`) resolves straight to
/// `Resolution::Item(ItemRef::Fn)` and needs no dispatch. An *interface* call
/// names the effect op, not a `fn`: name resolution leaves it as
/// `Resolution::Op`, and the binding to a provider `fn` is a compile-time
/// decision the driver makes by tree-searching the C2 provider table (sole impl →
/// use it; zero / two-or-more → a resolution error before codegen). The driver
/// owns that search (it holds the provider table — `ck_lower` must not depend on
/// `ck_resolve`); it hands the resolved `OpId → FnId` result down as this map, and
/// codegen folds an [`OpId`] callee through it into the *same*
/// [`FnId`]→`(module, op)`→floor-symbol path a concrete call already takes. The
/// dispatch is thus settled before codegen — codegen never picks a provider.
#[derive(Debug, Default, Clone)]
pub struct OpDispatch {
    by_op: HashMap<OpId, FnId>,
}

impl OpDispatch {
    /// An empty dispatch map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record that the interface operation `op` dispatches to provider `fn_id`.
    pub fn insert(&mut self, op: OpId, fn_id: FnId) {
        self.by_op.insert(op, fn_id);
    }

    /// The provider [`FnId`] bound to operation `op`, if the driver resolved one.
    #[must_use]
    pub(super) fn lookup(&self, op: OpId) -> Option<FnId> {
        self.by_op.get(&op).copied()
    }

    /// The distinct provider [`FnId`]s this dispatch binds any op to, ascending.
    /// The driver reads these to lower each **CkLang** provider fn (e.g.
    /// `StdoutLog::info`) as a user fn (FS3): an interface op that dispatches to a
    /// provider whose body is real CkLang over a syscall leaf must be emitted like
    /// any user fn, not routed to a floor symbol. Providers that are still
    /// `= intrinsic` are filtered by the driver against [`IntrinsicTargets`].
    #[must_use]
    pub fn provider_fns(&self) -> Vec<FnId> {
        let mut fns: Vec<FnId> = self.by_op.values().copied().collect();
        fns.sort_unstable_by_key(|f| f.0);
        fns.dedup();
        fns
    }
}

/// The built-in ambient `Assert` soft-op [`OpId`]s codegen special-cases. Unlike
/// interface ops, `Assert::*` is ambient — no effect row, no provider DI
/// (`decisions-assert-model.md`) — so codegen recognizes these ops directly and
/// lowers them to the floor's soft-assert leaf instead of routing them through
/// [`OpDispatch`]. The driver reads them off the project effect table (the
/// built-in `Assert` effect's `check` / `equal` operations) and threads them
/// down. Empty (`None`) for a path with no effect table (a single-file body,
/// which never calls `Assert::*`).
#[derive(Debug, Default, Clone, Copy)]
pub struct AssertOps {
    /// The `Assert::check(pred, hint)` soft-op, if the effect table registered it.
    pub check: Option<OpId>,
    /// The `Assert::equal(a, b, hint)` soft-op, if the effect table registered it.
    pub equal: Option<OpId>,
}

/// The driver-built **variant discriminant** map (P2.3): each bare-variant
/// `data` value's own [`TypeId`] to its integer **tag** — its 0-based index in
/// the parent's declaration-order variant list (`A = 0`, `B = 1`, …).
///
/// A bare (no-payload) variant value *is* this tag: one word, no header, no GC
/// (`docs/impl/memory-model/arenas.md`, the max-of-cases layout collapsing to a
/// tag when every case is empty). Codegen lowers a `Resolution::Variant`
/// reference to `iconst(tag)`, variant `==` to an integer compare of tags, and a
/// variant record field to that one embedded word. The tag is a purely nominal
/// fact of the interner's `data_info`, so — like [`IntrinsicTargets`] /
/// [`OpDispatch`] — the driver settles it (`ck_lower` must not depend on
/// `ck_resolve`) and hands the map down; codegen only reads it.
#[derive(Debug, Default, Clone)]
pub struct VariantTags {
    by_variant: HashMap<TypeId, i64>,
}

impl VariantTags {
    /// An empty map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record that the variant whose own [`TypeId`] is `variant` has tag `tag`.
    pub fn insert(&mut self, variant: TypeId, tag: i64) {
        self.by_variant.insert(variant, tag);
    }

    /// The tag of a bare variant, if `variant` names a registered one.
    #[must_use]
    pub(super) fn lookup(&self, variant: TypeId) -> Option<i64> {
        self.by_variant.get(&variant).copied()
    }
}
