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
use ck_span::Span;

use super::mock_layout::ScalarKind;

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

/// How a **syscall leaf**'s CkLang arguments marshal into the `ck_syscall(nr,
/// a1..a6)` call (`docs/stdlib.md` §3/§6.1). FS2's original shape was pure
/// pass-through; FS4's `mmap` injects fixed ABI constants around its one `bytes`
/// argument, so the shape is now per-op.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Marshal {
    /// The op's arguments map 1:1 to `a1..` in order — `Sys::write(fd, ptr, len)`
    /// → `ck_syscall(nr, fd, ptr, len)`, `Memory::os_release(region, bytes)` →
    /// `ck_syscall(11, region, bytes)` (the `munmap(addr, len)` ABI).
    PassThrough,
    /// The Linux x86-64 **anonymous private read-write `mmap`** shape
    /// (`Memory::os_acquire(bytes)`): the single `bytes` argument is `length`, and
    /// the compiler injects the fixed ABI constants around it — `ck_syscall(9,
    /// addr=0, length=bytes, prot=PROT_READ|PROT_WRITE=3,
    /// flags=MAP_PRIVATE|MAP_ANONYMOUS=0x22, fd=-1, offset=0)`. These constants are
    /// per-OS-table facts (Linux x86-64), not `.ck` source.
    MmapAnon,
    /// The Linux x86-64 **`openat`** shape (`Sys::openat(dirfd, path, flags,
    /// mode)`, FS6): the `path` argument is a `String` `(ptr, len)` pair, but the
    /// kernel reads a NUL-terminated C string, so only its `ptr` marshals —
    /// `ck_syscall(257, dirfd, path_ptr, flags, mode)`. `dirfd` / `flags` / `mode`
    /// pass through as scalars. The trailing NUL rides in the source literal
    /// (`"…\0"`), so no byte is fabricated in codegen.
    OpenAt,
}

/// A **syscall leaf**'s per-OS target (`docs/stdlib.md` §2/§3): the Linux x86-64
/// syscall *number* the intrinsic lowers to, plus how its arguments marshal. This
/// is a **syscall leaf** — a syscall
/// leaf does not resolve to a linked symbol; codegen marshals its arguments and
/// emits `call ck_syscall(nr, a1..a6)` to the hand-asm trampoline
/// (`crt/ck_start.s`), which holds the sole `syscall` instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SyscallSpec {
    /// The Linux x86-64 syscall entry number (loaded into `rax` by the
    /// trampoline). `Sys::write` → `1`, `mmap` → `9`, `munmap` → `11`.
    pub nr: i64,
    /// How the op's arguments marshal into the `ck_syscall` call.
    pub marshal: Marshal,
}

/// The per-OS syscall table (Linux x86-64): a registered floor intrinsic's
/// `(module, op)` name → its [`SyscallSpec`]. Keyed by the same `(module, op)`
/// pair [`intrinsic_target`] uses, so a syscall leaf's identity comes from the
/// callee fn's registered name (the `ck_resolve` intrinsics registry), never from
/// string-matching the call site. `Sys::write` → `write`(1); `Memory::os_acquire`
/// → `mmap`(9) with the anon-private-rw marshalling; `Memory::os_release` →
/// `munmap`(11) pass-through. Linux-only by design (`docs/stdlib.md` §6.5); a non-Linux
/// target would add its own table.
pub(super) fn syscall_spec(module: &str, op: &str) -> Option<SyscallSpec> {
    // Stage A: the live floor keys off the BODY OPCODE (`= intrinsic.<op>`), so
    // the syscall table matches the raw opcode (`mmap` / `munmap` / `write` /
    // …) module-agnostically — `Floor.mmap`'s body is `intrinsic.mmap`,
    // `Floor.write_bytes`'s is `intrinsic.write`. The trailing `(module, op)`
    // arms are the coexisting bare-`= intrinsic` compounds (Memory/Sys), whose
    // registry key is the fn NAME (`os_acquire` → `mmap`) — deleted at A2.
    if let Some(spec) = syscall_by_opcode(op) {
        return Some(spec);
    }
    match (module, op) {
        // `Sys::write(fd, str)` and FS6's `Sys::write_bytes(fd, region, len)` are
        // both `write`(1) pass-through — a `String` and a `Region` each marshal to
        // one base-pointer word, so both become `write(fd, base, len)`.
        ("Sys", "write" | "write_bytes") => Some(SyscallSpec {
            nr: 1,
            marshal: Marshal::PassThrough,
        }),
        ("Memory", "os_acquire") => Some(SyscallSpec {
            nr: 9,
            marshal: Marshal::MmapAnon,
        }),
        ("Memory", "os_release") => Some(SyscallSpec {
            nr: 11,
            marshal: Marshal::PassThrough,
        }),
        // FS6: `openat`(257) opens the meta stream (path → NUL-terminated `ptr`).
        ("Sys", "openat") => Some(SyscallSpec {
            nr: 257,
            marshal: Marshal::OpenAt,
        }),
        // MA1.0: `close`(3) closes the per-emit meta-stream fd — one scalar
        // `fd` argument, pass-through.
        ("Sys", "close") => Some(SyscallSpec {
            nr: 3,
            marshal: Marshal::PassThrough,
        }),
        // MA3b: the time pair (the tick/park substrate). `clock_gettime`(228)
        // reads into a caller-owned CkLang-built `timespec` region (the out
        // pointer is its one base word); `nanosleep`(35) sleeps the
        // caller-built `timespec` (`rem` passed as the scalar 0 = NULL by the
        // CkLang caller). Both marshal pass-through — no new shape.
        ("Sys", "clock_gettime") => Some(SyscallSpec {
            nr: 228,
            marshal: Marshal::PassThrough,
        }),
        ("Sys", "nanosleep") => Some(SyscallSpec {
            nr: 35,
            marshal: Marshal::PassThrough,
        }),
        _ => None,
    }
}

/// The syscall leaf a raw floor OPCODE names — the Linux x86-64 number + its
/// argument marshalling, keyed off the `= intrinsic.<opcode>` body verbatim
/// (`Floor.ck`). `mmap` injects the anon-private-rw ABI constants; `openat`
/// drops the path `String`'s length word; every other syscall marshals
/// pass-through. A non-syscall opcode (`iadd`, `load`, …) returns `None` — it is
/// a machine-op ([`is_machine_op`]) or not a floor leaf at all.
fn syscall_by_opcode(op: &str) -> Option<SyscallSpec> {
    let (nr, marshal) = match op {
        "mmap" => (9, Marshal::MmapAnon),
        "munmap" => (11, Marshal::PassThrough),
        "write" => (1, Marshal::PassThrough),
        "openat" => (257, Marshal::OpenAt),
        "close" => (3, Marshal::PassThrough),
        "clock_gettime" => (228, Marshal::PassThrough),
        "nanosleep" => (35, Marshal::PassThrough),
        _ => return None,
    };
    Some(SyscallSpec { nr, marshal })
}

/// Whether `(module, op)` names a **machine-op leaf** (`docs/stdlib.md` §2): a floor
/// intrinsic that lowers to a *single Cranelift IR op*, not a syscall and
/// not a syscall. `Memory::handle_at` → `iadd`, `load` → `load`, `store` →
/// `store`, `size_of<T>` → a compile-time `iconst`. Like [`syscall_spec`] this is
/// a freestanding leaf (no external symbol), so the link-mode predicate must not
/// mistake it for an unlowerable leaf.
#[must_use]
pub(super) fn is_machine_op(module: &str, op: &str) -> bool {
    // Stage A: the live floor keys off the BODY OPCODE. Every scalar-ISA opcode
    // and the memory `load`/`store` emit a single Cranelift op through the
    // format-driven strategy ([`super::format`]); recognized module-agnostically
    // off the raw opcode (`Floor.iadd`'s body is `intrinsic.iadd`,
    // `Floor.handle_at`'s is `intrinsic.iadd`, `Floor.ieq`'s is
    // `intrinsic.icmp_eq`). Syscalls are NOT here — they fall through to
    // [`syscall_spec`].
    if super::format::is_machine_opcode(op) {
        return true;
    }
    matches!(
        (module, op),
        // Coexisting bare-`= intrinsic` compounds (Memory/Bytes — A1), keyed by
        // fn NAME. `handle_at`/`size_of` have no opcode form above; `of_str`/
        // `str_len` are the String ABI-word selection tier.
        ("Memory", "handle_at" | "load" | "store" | "size_of") | ("Bytes", "of_str" | "str_len")
    )
}

/// The driver-settled **turbofish type-width map** (FS4): each turbofished
/// `Memory` machine-op call-site (`load::<T>` / `store::<T>` / `handle_at::<T>` /
/// `size_of::<T>`) keyed by its **callee span** to the scalar kind of its pinned
/// `T`. `ck_lower` must not depend on `ck_resolve`/`ck_types`, so the driver reads
/// each call's turbofish off the CST, lifts it, and hands the decision down — like
/// [`IntrinsicTargets`] / [`VariantTags`] — and codegen only reads it: `load<T>`
/// needs `T`'s Cranelift type (the value it loads), `size_of<T>` needs `T`'s byte
/// width. Keyed by `Span` (globally unique in the closure) because a Floor IR
/// `ExprId` is scoped to one body and this map spans `main` + its user fns.
#[derive(Debug, Default, Clone)]
pub struct MemTypes {
    by_call: HashMap<Span, ScalarKind>,
}

impl MemTypes {
    /// An empty map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record that the `Memory` machine-op call whose callee occupies `span` was
    /// turbofished with a `T` of scalar kind `kind`.
    pub fn insert(&mut self, span: Span, kind: ScalarKind) {
        self.by_call.insert(span, kind);
    }

    /// The scalar kind of the `T` pinned at the call whose callee is `span`, if the
    /// driver resolved one.
    #[must_use]
    pub(super) fn lookup(&self, span: Span) -> Option<ScalarKind> {
        self.by_call.get(&span).copied()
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
/// (`docs/decisions/decisions-assert-model.md`) — so codegen recognizes these ops directly and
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
    /// The CkLang assert floor's `Assert::soft_check` fn (FS-test), when the
    /// driver armed the freestanding test path: the assert tier still evaluates
    /// the predicate and materializes the text/hint/site, but the observation
    /// call targets this emitted user fn
    /// (the `Alloc` → `Call(Arena::alloc)` precedent). `None` on a run path
    /// — an unarmed path has no observation sink and fails honestly (FS8).
    pub target: Option<FnId>,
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
