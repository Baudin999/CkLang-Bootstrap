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

use ck_hir::{FnId, OpId, Symbol, TypeId};
use ck_lower::layout::ValueRepr;
use ck_span::Span;

/// The hand-asm syscall trampoline (`crt/ck_start.s`), imported and resolved
/// against `ck_start.o` at link time. `i64 ck_syscall(i64 nr, i64 a1..a6)` — the
/// `SysV` `call` codegen emits; the trampoline shifts the args into the kernel's
/// syscall registers and executes the sole `syscall` instruction (`docs/stdlib.md`
/// §6.1). Every **syscall leaf** (`Floor::write_bytes`, `mmap`, `munmap`) lowers to
/// a `call` on this, whether reached from `ck_entry`, a user fn, or an actor. Named
/// here (off `ck_driver`'s `R5_ABI_PATH`, which scans `call.rs`) so the emit site keys
/// off a constant, never a bare string literal R5 would read as a type selection.
pub(super) const SYSCALL_SYMBOL: &str = "ck_syscall";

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

    /// Whether `fn_id` is the recurring-tick grain — the one registration that
    /// appends a row to the program-wide timer table ([`super::tick`]).
    ///
    /// **Opcode-keyed, exactly like the emit path** (`call.rs` compares the
    /// same `tick::OP_TICK`): the callee's registered identity
    /// decides, never the fn's spelling at the call site. Public so the driver's
    /// size query answers "does this program register a tick?" with the same
    /// test codegen answers "is this call a registration?" with — one constant,
    /// two readers, no name match.
    #[must_use]
    pub fn is_tick(&self, fn_id: FnId) -> bool {
        self.by_fn
            .get(&fn_id)
            .is_some_and(|(_, op)| op == super::tick::OP_TICK)
    }

    /// Every registered floor intrinsic and its opcode — the leaf table the
    /// driver's raise facts are built from (`compile::raise::FloorLeaves`).
    pub fn leaves(&self) -> impl Iterator<Item = (FnId, &str)> {
        self.by_fn.iter().map(|(&f, (_, op))| (f, op.as_str()))
    }

    /// The `(module, op)` qualified name of an intrinsic fn, if `fn_id` is one.
    #[must_use]
    pub(super) fn lookup(&self, fn_id: FnId) -> Option<(&str, &str)> {
        self.by_fn
            .get(&fn_id)
            .map(|(m, o)| (m.as_str(), o.as_str()))
    }
}

/// The driver-settled **intrinsic-body operand reshape** (parallel to
/// [`IntrinsicTargets`]): for each floor intrinsic fn whose `= intrinsic.<op>(…)`
/// body applies a **record projection** to one of its operands, the per-operand
/// plan the emitter replays at the call site. `Floor::address_at(base: Region,
/// offset: usize) = intrinsic.iadd(base.offset, offset)` reshapes operand 0 —
/// `base.offset` projects the `offset` field of the `base` param — while operand
/// 1 (`offset`) passes straight through.
///
/// An intrinsic body emits exactly ONE op on MATERIALIZED operands; materializing
/// an operand is ordinary expression evaluation through the one generic value law,
/// **record projections included**. So each entry's `Vec<Option<Symbol>>` is
/// indexed by operand position: `None` — the operand is a bare positional param,
/// so the call argument at that position is emitted as-is (the 1:1 leaves, every
/// operand `None`); `Some(field)` — the operand is a `receiver.field` member
/// access whose receiver is the positional param, so codegen projects `field`
/// (one word) off the call argument at that position ([`super::record_value::emit_record_field`]).
/// This is *not* a "record in scalar position → first field" rule and *not*
/// keyed on any fn name: it replays the field the SOURCE names, or nothing.
///
/// The driver reads each intrinsic body's operand list off the CST and settles
/// this table (`ck_lower` must not depend on `ck_resolve`), like every other map
/// here; codegen only reads it, keyed by the callee [`FnId`]. A fn with no
/// reshaping operand contributes no row — its absence is an all-pass-through
/// crossing, identical to today.
#[derive(Debug, Default, Clone)]
pub struct IntrinsicReshape {
    by_fn: HashMap<FnId, Vec<Option<Symbol>>>,
}

impl IntrinsicReshape {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record `fn_id`'s per-operand reshape plan: `plan[i]` is `Some(field)` when
    /// operand `i` projects `field` off its positional param, `None` when it
    /// passes the call argument through.
    pub fn insert(&mut self, fn_id: FnId, plan: Vec<Option<Symbol>>) {
        self.by_fn.insert(fn_id, plan);
    }

    /// Whether `fn_id`'s body projects one of its operands.
    #[must_use]
    pub fn contains(&self, fn_id: FnId) -> bool {
        self.by_fn.contains_key(&fn_id)
    }

    /// The per-operand reshape plan of an intrinsic fn, if the driver settled one.
    /// `None` means every operand passes through (no row); codegen then emits over
    /// the call arguments unchanged.
    #[must_use]
    pub(super) fn lookup(&self, fn_id: FnId) -> Option<&[Option<Symbol>]> {
        self.by_fn.get(&fn_id).map(Vec::as_slice)
    }
}

/// How a **syscall leaf**'s CkLang arguments marshal into the `ck_syscall(nr,
/// a1..a6)` call (`docs/stdlib.md` §3/§6.1). FS2's original shape was pure
/// pass-through; FS4's `mmap` injects fixed ABI constants around its one `bytes`
/// argument, so the shape is now per-op.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Marshal {
    /// The op's arguments map 1:1 to `a1..` in order — `Floor::write_bytes(fd, buf, len)`
    /// → `ck_syscall(nr, fd, ptr, len)`, `Floor::munmap(base, bytes)` →
    /// `ck_syscall(11, base, bytes)` (the `munmap(addr, len)` ABI).
    PassThrough,
    /// The Linux x86-64 **anonymous private read-write `mmap`** shape
    /// (`Floor::mmap(bytes)`): the single `bytes` argument is `length`, and
    /// the compiler injects the fixed ABI constants around it — `ck_syscall(9,
    /// addr=0, length=bytes, prot=PROT_READ|PROT_WRITE=3,
    /// flags=MAP_PRIVATE|MAP_ANONYMOUS=0x22, fd=-1, offset=0)`. These constants are
    /// per-OS-table facts (Linux x86-64), not `.ck` source.
    MmapAnon,
    /// The Linux x86-64 **`openat`** shape (`Floor::openat(dirfd, path, flags,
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
    /// trampoline). `Floor::write_bytes` → `1`, `mmap` → `9`, `munmap` → `11`.
    pub nr: i64,
    /// How the op's arguments marshal into the `ck_syscall` call.
    pub marshal: Marshal,
}

/// The per-OS syscall table (Linux x86-64): a floor leaf's **body opcode** →
/// its [`SyscallSpec`]. The live floor keys off the opcode named in source
/// (`Floor.mmap`'s body is `intrinsic.mmap`, `Floor.write_bytes`'s is
/// `intrinsic.write`), so the table matches the raw opcode module-agnostically
/// ([`syscall_by_opcode`]) — the fn name never decides, so this resolution is
/// name-blind: no `(module, fn)` arm survives. The `mmap`/`munmap` pairing that
/// used to live in the condemned `Memory` rump is now ordinary CkLang in
/// `Alloc.ck` (`os_acquire = Region { offset: Floor::mmap(bytes), size: bytes }`),
/// resolving through the raw `Floor::mmap`/`Floor::munmap` opcode leaves here.
/// Linux-only by design (`docs/stdlib.md` §6.5); a non-Linux target would add
/// its own table.
pub(super) fn syscall_spec(op: &str) -> Option<SyscallSpec> {
    syscall_by_opcode(op)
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
        // IO widening (owner decision, 2026-07-19): file read + the socket family.
        "read" => (0, Marshal::PassThrough),
        "socket" => (41, Marshal::PassThrough),
        "connect" => (42, Marshal::PassThrough),
        "sendto" => (44, Marshal::PassThrough),
        "recvfrom" => (45, Marshal::PassThrough),
        "bind" => (49, Marshal::PassThrough),
        "listen" => (50, Marshal::PassThrough),
        "getsockname" => (51, Marshal::PassThrough),
        "setsockopt" => (54, Marshal::PassThrough),
        "accept4" => (288, Marshal::PassThrough),
        // A file's size without a buffer: `lseek(fd, 0, SEEK_END)`.
        "lseek" => (8, Marshal::PassThrough),
        _ => return None,
    };
    Some(SyscallSpec { nr, marshal })
}

/// Whether an intrinsic call lowers as a **machine-op** (`docs/stdlib.md` §2):
/// a floor leaf that emits a *single Cranelift IR op*, not a syscall. The live
/// floor keys off the **body opcode** — every scalar-ISA opcode and the memory
/// `load`/`store` route through the format-driven strategy ([`super::format`]),
/// recognized module-agnostically off the raw opcode (`Floor.iadd`'s body is
/// `intrinsic.iadd`, `Floor.address_at`'s is `intrinsic.iadd`, `Floor.ieq`'s is
/// `intrinsic.icmp_eq`); the fn name never decides. Syscalls are NOT here —
/// they fall through to [`syscall_spec`]. There is no name-keyed arm: the last
/// (the condemned `Bytes` String word-selectors) retired to pure CkLang over
/// the newtype convention (`s.value` rep read + `String((| .. |))` ctor).
#[must_use]
pub(super) fn is_machine_op(_module: &str, op: &str) -> bool {
    super::format::is_machine_opcode(op)
}

/// The driver-settled **turbofish type-repr map** (FS4): each turbofished
/// `Memory` machine-op call-site (`load::<T>` / `store::<T>` / `address_at::<T>` /
/// `size_of::<T>`, and the `fcvt_from_sint::<To, From>` conversion leaf) keyed by
/// its **callee span** to the general [`ValueRepr`] of its pinned `T` (the FIRST
/// turbofish — `T` for `load`, the target `To` for `fcvt_from_sint`). Carries the
/// WIDTH-GENERAL repr — a leaf at its genuine width ([`ValueRepr::Scalar`], every
/// `u8`…`u64`/`f32`/`f64`), the `String` `(ptr, len)` pair, or a bare-variant tag
/// — never a 4-bucket kind: `load::<u16>` / `::<u32>` / a float-typed
/// `fcvt_from_sint` result all ride it, so codegen derives the Cranelift type off
/// the repr via the one generic law. `ck_lower` must not depend on
/// `ck_resolve`/`ck_types`, so the driver reads each call's turbofish off the CST,
/// lifts it, and hands the decision down — like [`IntrinsicTargets`] /
/// [`VariantTags`]. Keyed by `Span` (globally unique in the closure) because a
/// Floor IR `ExprId` is scoped to one body and this map spans `main` + its user
/// fns.
///
/// **Per-stamp (LC6):** the callee span is SHARED across every monomorphization
/// of a generic template (`Alloc::read<u8>` and `Alloc::read<u16>` alias the one
/// `Floor::load::<T>` site in `Alloc.ck`), so the key is `(span, stamp)` — the
/// stamp being the emitted body's [`FnId`] for a monomorphized copy, `None` for
/// a plain / entry body. A stamp records the SUBSTITUTED concrete width under
/// `(span, Some(stamp))`; codegen looks it up with the active body's `FnId`,
/// falling back to the `(span, None)` plain entry.
#[derive(Debug, Default, Clone)]
pub struct MemTypes {
    by_call: HashMap<(Span, Option<FnId>), ValueRepr>,
    /// The **compile-time scalar folds** — every site the driver settled to a
    /// number, keyed by the same `(span, stamp)` discipline as `by_call`.
    /// Codegen bakes each as an `iconst` in place of the node: a compile-time
    /// query never survives to a runtime emission. Two surfaces of one law
    /// (`plan_sizes.md` §1.1, `sizeof<T>() = T.size`) feed it — the ambient
    /// `sizeof::<T>()` call (owner, 2026-07-22), keyed by its CALLEE span, and
    /// a type's attribute read `T.size` / `T.bits` / `T.signed` / `T.float`
    /// (§1.3), keyed by the ACCESS span. Both fold through the driver's one
    /// `ck_types` call; neither is re-derived here.
    const_folds: HashMap<(Span, Option<FnId>), i64>,
}

impl MemTypes {
    /// An empty map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record the compile-time value the driver folded for the node at `span`,
    /// in the body emitted under `stamp` — a `sizeof::<T>()` callee's byte
    /// footprint, or a `T.<attr>` access's attribute value.
    pub fn insert_const_fold(&mut self, span: Span, stamp: Option<FnId>, value: i64) {
        self.const_folds.insert((span, stamp), value);
    }

    /// The compile-time value folded for the node at `span` in the body
    /// currently being emitted (`active` = its [`FnId`], `None` for a plain /
    /// entry body) — the per-stamp entry if one exists, else the plain entry.
    #[must_use]
    pub(super) fn const_fold_at(&self, span: Span, active: Option<FnId>) -> Option<i64> {
        self.const_folds
            .get(&(span, active))
            .or_else(|| self.const_folds.get(&(span, None)))
            .copied()
    }

    /// Record the result-type representation `repr` of the machine-op call whose
    /// callee occupies `span`, in the body emitted under `stamp` (`None` for a
    /// plain / entry body; `Some(fn_id)` for a monomorphized stamp).
    pub fn insert(&mut self, span: Span, stamp: Option<FnId>, repr: ValueRepr) {
        self.by_call.insert((span, stamp), repr);
    }

    /// The [`ValueRepr`] recorded for the call at `span` in the body currently
    /// being emitted (`active` = its [`FnId`], `None` for a plain / entry body):
    /// the per-stamp `(span, active)` entry if one exists, else the plain
    /// `(span, None)` entry — so a plain body reads the shared width and a stamp
    /// reads its own substituted one.
    #[must_use]
    pub(super) fn lookup(&self, span: Span, active: Option<FnId>) -> Option<&ValueRepr> {
        self.by_call
            .get(&(span, active))
            .or_else(|| self.by_call.get(&(span, None)))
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
    pub fn lookup(&self, op: OpId) -> Option<FnId> {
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
    /// The `Assert::is_true(cond, hint)` soft-op — `check` under the roster's
    /// other name (owner rulings #4/#44: renamed from `true`, because the
    /// literal owns that name). One lowering serves both.
    pub is_true: Option<OpId>,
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
