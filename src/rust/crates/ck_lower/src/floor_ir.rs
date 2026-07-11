//! The **Floor IR** — the "how it lowers" owned form, one stage past the HIR.
//!
//! CST = what we wrote; [HIR](ck_hir) = how it resolves; **Floor IR** = how it
//! lowers; Cranelift IR = how it runs. Since LC2 the Floor IR is **no longer a
//! near-identity rename of the HIR**: a body is a small CFG — [`BlockData`]s
//! holding straight-line statements and ending in a [`Terminator`] — over an
//! expression arena whose *scalar tier is primitive*:
//!
//! - [`ExprKind::Const`] — an immediate scalar, folded from source by the pass
//!   (an `Int` literal's parsed value, a `String` literal's decoded bytes, a
//!   `Bool` pattern constant). Codegen materializes it mechanically; no span
//!   re-reading.
//! - [`ExprKind::ScalarOp`] / [`ExprKind::UnaryOp`] — arithmetic and
//!   comparisons over one-word scalars (int or float, driven by the node's
//!   [`LeafRepr`] tag), a 1:1 map to Cranelift ops.
//! - [`ExprKind::Call`] — a direct call (the callee is a resolved [`Resolution`]
//!   reference; provider dispatch stays a driver-settled map).
//! - The CFG — [`Terminator::Branch`] / [`Terminator::Jump`] + block params —
//!   which the pass desugars a scalar `match` into (a decision tree of tag /
//!   constant compares merging through a block param). There is **no high-level
//!   `Match` node and no nested `Block` node**: the pass flattens every block
//!   and lowers every in-frame `match`; a `match` it cannot desugar is an
//!   honest [`crate::LowerError`], never a half-lowered node.
//!
//! Since LC3 the body also carries the **memory primitive tier** — the frame
//! forms every record construct desugars into **in the pass**:
//!
//! - [`ExprKind::FrameAlloc`] — the pass's explicit *frame-local* allocation
//!   decision: a fixed-size slot codegen maps mechanically to a Cranelift
//!   stack slot (today's non-escaping record placement, P2.2). The *arena*
//!   allocation form is [`ExprKind::Alloc`] (LC4) — since FS5-Arena the
//!   unarmed paths' interim only (see the variant's docs).
//! - [`ExprKind::Load`] / [`ExprKind::Store`] — one value's word(s) read /
//!   written at `addr + offset`, the repr and offset computed by the pass
//!   ([`crate::layout`]); codegen never re-derives either.
//! - [`ExprKind::Offset`] — `base + index * stride`, the strided element
//!   address (its first producer is the LC4 list desugaring).
//!
//! A record construction is a `FrameAlloc` bound to a synthetic local plus
//! per-field `Store`s; a field projection / destructure is a `Load` at the
//! field's offset; a `with`-update copies the source frame word-for-word then
//! `Store`s the overridden fields — no new primitive.
//!
//! Since LC7 the vocabulary also carries the **indirect-call tier** —
//! [`ExprKind::FuncAddr`] (materialize a function pointer) and
//! [`ExprKind::CallIndirect`] (call through one, under an [`IndirectSig`]
//! declared signature), plus the two-word closure value repr
//! ([`crate::layout::ValueRepr::Closure`], the `(fn_ptr, env_ptr)` pair). No
//! pass-side producer yet: LC8's closure conversion is the first, and
//! `Supervisor.ck`'s call-compiled-behavior (`FS7a`) consumes the same
//! primitive; the LC7 gate constructs the shape synthetically.
//!
//! Since LC4 the **list / String-`+` tier desugars in the pass too**: a list
//! literal is an [`ExprKind::Alloc`] (the arena leaf call) plus strided
//! [`ExprKind::Store`]s, an index-read an [`ExprKind::Offset`] +
//! [`ExprKind::Load`], and a String-typed `+` an `Alloc(len_l + len_r)` plus
//! two **CFG byte-copy loops** (the first back-edges in the IR — see
//! [`BlockId`]) yielding an [`ExprKind::StrValue`] two-word result. Since LC5
//! mixed unions desugar as **tagged records** over the LC3 primitives (no new
//! node). The transitional remainder is the **mock-region residue** (E3–E5;
//! retires with mock typing): [`ExprKind::List`] only as a mock `state { }`
//! field-initializer's bare root, [`ExprKind::Index`] /
//! [`ExprKind::FieldAccess`] only over mock-region receivers,
//! [`ExprKind::Record`] only as a mock `.append` argument, the untyped
//! [`ExprKind::BinaryOp`] only in the unchecked mock sliver, and
//! [`ExprKind::ListMutate`] whole.
//!
//! PROJECTION INVARIANT (mirrors the HIR's): every Floor IR node carries the
//! source [`Span`] of the HIR node it lowered from; a node synthesized by a
//! desugaring (a pattern constant, a scrutinee reference) inherits the span of
//! its nearest source ancestor — so a downstream error, panic, or failed assert
//! still points at real source.
//!
//! Block parameters are **synthetic [`LocalId`]s**: codegen binds each block's
//! Cranelift block-param values into its local-slot map at block entry, so a
//! reference to a block param is an ordinary [`ExprKind::Ref`] to a local. The
//! pass allocates synthetic locals above every id the HIR body uses.

use std::collections::HashMap;

use ck_span::Span;
use ck_types::Ty;

pub use ck_hir::{BinOp, Resolution, UnOp};
use ck_hir::{FnId, LocalId, Symbol};

use ck_hir::LeafRepr;

use crate::layout::ValueRepr;

mod builder;
pub use builder::BodyBuilder;

mod scalar;
pub use scalar::{ConstVal, ScalarBinOp};

mod stmt;
pub use stmt::{LetBinding, Stmt, StmtKind};

/// A node in one Floor IR body's expression arena. Scoped to that [`Body`];
/// never compared across bodies. Distinct from [`ck_hir::ExprId`] — the two
/// arenas are independent, so a Floor IR id is keyed only against Floor IR
/// side-tables.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ExprId(pub u32);

/// One basic block in a [`Body`]'s CFG, laid out in emission order. Since LC4
/// the CFG may carry **back-edges** (a desugared String-`+` byte-copy loop);
/// the invariant codegen relies on is narrower than "forward-only": every
/// **param-carrying** block has at least one predecessor with a *smaller* id
/// (the entry jump into a loop head / merge block), so its params are always
/// materialized by an earlier block's jump before the block itself is emitted.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct BlockId(pub u32);

/// One lowered Floor IR expression node: its [`ExprKind`] and its source
/// [`Span`] (the projection — never absent).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

/// The shape of a lowered Floor IR expression: the LC2 primitive scalar tier
/// (`Const` / `ScalarOp` / `UnaryOp` / `Call` / `Ref`), plus the transitional
/// high-level tier that retires in LC3–LC5 (see the module docs). A HIR form
/// neither tier lowers yet becomes a spanned [`ExprKind::Unsupported`], which
/// keeps the arena total while codegen rejects it honestly.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ExprKind {
    /// An immediate scalar (see [`ConstVal`]).
    Const(ConstVal),
    /// A resolved value reference, carrying the resolver's outcome unchanged.
    /// A reference to a **block param** or a pass-synthesized temporary is a
    /// `Ref(Resolution::Local)` to a synthetic local (see the module docs).
    Ref(Resolution),
    /// `callee(args…)` — a direct call. The callee is a [`Ref`](ExprKind::Ref)
    /// to a resolved fn / effect op; interface-op dispatch stays the driver's
    /// compile-time map (codegen folds it, never picks a provider).
    Call {
        /// The expression being called.
        callee: ExprId,
        /// The argument expressions, in order.
        args: Vec<ExprId>,
    },
    /// `a op b` over one-word scalars — arithmetic or comparison, emitted as a
    /// single Cranelift op. The [`LeafRepr`] `ty` tag drives codegen's ONE
    /// mechanical dispatch: a float repr → `fadd`/`fsub`/`fmul`/`fdiv`/`fcmp`,
    /// an integer repr → `iadd`/`isub`/`imul`/`icmp` (signed vs unsigned
    /// compare from the repr's `signed`). The **primitive-op tier** (A3) —
    /// **not** a floor leaf, so the ISA row-set is unchanged (`plan_values.md`
    /// §3a/A3/B0). One node for every scalar class; a new width is a new
    /// declared leaf, never a new node.
    ScalarOp {
        /// The operator (see [`ScalarBinOp`]).
        op: ScalarBinOp,
        /// The scalar repr the op runs at — selects int vs float and, for an
        /// integer compare, signedness.
        ty: LeafRepr,
        /// Left operand.
        a: ExprId,
        /// Right operand.
        b: ExprId,
    },
    /// A **scalar repr conversion** (A4) — the value-turbofish `expr::<T>`
    /// surface where a value's target repr differs from its source repr.
    /// Codegen emits the single mechanical Cranelift op from the `(from, to)`
    /// tags: both float → `fdemote` (wider → narrower) / `fpromote` (narrower →
    /// wider) / identity (same repr). The **primitive-op tier** — **not** a
    /// floor leaf, so the ISA row-set is unchanged (`plan_values.md` §3a/A4/B0).
    /// A same-repr pin never reaches here (the pass folds it to the bare value).
    /// Only float→float conversions have a producer today; the B1 integer tier
    /// rides this same node (`sextend`/`uextend`/`ireduce`) for free.
    ScalarConvert {
        /// The source (operand) scalar repr.
        from: LeafRepr,
        /// The target scalar repr the value is converted to.
        to: LeafRepr,
        /// The value being converted (one scalar word).
        value: ExprId,
    },
    /// `op operand` — a prefix unary operator.
    UnaryOp {
        /// The operator.
        op: UnOp,
        /// The operand.
        operand: ExprId,
    },
    /// **Transitional** (mock residue since LC4): a binary operator the pass
    /// could not prove integer-scalar — a `String` `==` (byte compare, still
    /// codegen's assert tier) and any operator in a body lowered without
    /// types (the unchecked mock sliver), which codegen still dispatches by
    /// operand shape. A **typed** String `+` no longer reaches codegen: the
    /// pass desugars it (LC4) into `Alloc` + two byte-copy loops.
    BinaryOp {
        /// The operator.
        op: BinOp,
        /// Left operand.
        lhs: ExprId,
        /// Right operand.
        rhs: ExprId,
    },
    /// A **frame-local allocation** (LC3): a fixed-size slot in the enclosing
    /// function frame, the pass's explicit placement decision for a
    /// non-escaping record (P2.2). Codegen maps it mechanically to a Cranelift
    /// stack slot and yields the slot's base pointer (one word). The pass
    /// allocates each `FrameAlloc` exactly once, as a `let`-bound value of a
    /// synthetic local — every later use is a [`Ref`](ExprKind::Ref) to that
    /// local, so the slot is created once.
    FrameAlloc {
        /// The frame slot's byte size (Σ of the planned field widths).
        size: u32,
    },
    /// Read one value's word(s) at `addr + offset` (LC3): a field projection /
    /// destructure bind, its offset and word shape computed **by the pass**
    /// from the receiver's planned layout ([`crate::layout`]).
    Load {
        /// The base-address expression (a `Ref` to a frame-base local).
        addr: ExprId,
        /// The byte offset from `addr`.
        offset: u32,
        /// The word shape to read — one `i64`, a `(ptr, len)` pair, …
        repr: ValueRepr,
    },
    /// Write one value's word(s) at `addr + offset` (LC3): a record field
    /// initialization or a `with`-override, evaluated in effect position (a
    /// [`StmtKind::Expr`] statement). The value's own form fixes its word
    /// list (an `Int` one word, a `String` its pair) — the same words a call
    /// argument materializes as.
    Store {
        /// The base-address expression (a `Ref` to a frame-base local).
        addr: ExprId,
        /// The byte offset from `addr`.
        offset: u32,
        /// The value whose word(s) are stored consecutively from `offset`.
        value: ExprId,
    },
    /// `base + index * stride` (LC3) — the strided element address. Producers
    /// (LC4): the list index-read and the concat byte-copy loop.
    Offset {
        /// The buffer base address.
        base: ExprId,
        /// The element index (a one-word scalar).
        index: ExprId,
        /// The element stride in bytes.
        stride: u32,
    },
    /// An **arena allocation** (LC4) — the pass's explicit "this value lives
    /// in the actor arena" decision. Since FS5-Arena this node survives only
    /// on the **unarmed** paths (actor / test / mock — the libc + `ck_rt`
    /// link), where codegen maps it 1:1 to `call ck_rt_alloc(size)`, the
    /// plan.md §4 interim that codegen rejects it honestly since FS8 (no `ck_rt_alloc` exists) — it survives only as unarmed unit-test vocabulary and the honest error's carrier; an armed `fn main`
    /// path ([`crate::ArenaFacts`]) never emits it — the allocation desugars
    /// to a [`Call`](ExprKind::Call) on the CkLang `Arena::alloc` over the
    /// [`CellBase`](ExprKind::CellBase) current-arena cell (the `docs/lowering.md` §4 seam,
    /// closed). Yields the block's base pointer, one word; always `let`-bound
    /// by the pass. The arena-footprint walk counts it by its recorded type —
    /// the pass stamps the allocated value's checked type (`String` for a
    /// concat, the list type for a literal) exactly as the old nodes were.
    Alloc {
        /// The byte size to allocate (a one-word scalar).
        size: ExprId,
    },
    /// The two-word `(ptr, len)` **String value** assembled from its component
    /// words (LC4) — the result of a desugared concatenation. The value shape
    /// is the unchanged String pair; this node only composes it from two
    /// already-computed scalar words (codegen pushes both, mechanically).
    StrValue {
        /// The content pointer word.
        ptr: ExprId,
        /// The byte-length word.
        len: ExprId,
    },
    /// Materialize a **function pointer** (LC7) — one pointer word naming an
    /// emitted function. Codegen maps it 1:1 to Cranelift `func_addr` against
    /// the callee's declared `FuncId`; the referenced fn must be one of the
    /// emitted user fns (a hoisted closure body under LC8, the compiled
    /// behavior a `Supervisor.ck` dispatches under `FS7a`).
    FuncAddr {
        /// The function whose address is taken.
        func: FnId,
    },
    /// Call through a **function pointer** (LC7) — Cranelift `call_indirect`
    /// against the [`IndirectSig`]-declared signature. The indirect-call ABI
    /// under the two-word closure value `(fn_ptr, env_ptr)`
    /// ([`crate::layout::ValueRepr::Closure`]): a converted lambda call (LC8)
    /// is `CallIndirect(fn_ptr, [env_ptr, …args])`, and `Supervisor.ck`'s
    /// call-compiled-behavior (`FS7a`) consumes exactly this primitive. No
    /// producer in the pass yet — LC8's closure conversion is the first; the
    /// LC7 gate constructs the shape synthetically at the driver level.
    CallIndirect {
        /// The function-pointer word being called through.
        fn_ptr: ExprId,
        /// The declared signature the call is made under.
        sig: IndirectSig,
        /// The argument expressions, in order.
        args: Vec<ExprId>,
    },
    /// A record-construction literal `R { f: e, … }`, fields in source order
    /// (P2.2). Since LC3 every record-like position desugars to
    /// [`FrameAlloc`](ExprKind::FrameAlloc) + [`Store`](ExprKind::Store)s, and
    /// since LC4 a list element desugars to per-field strided `Store`s too —
    /// this node survives **only** as a mock `.append` argument (the E4/E5
    /// residue), where codegen stores it through the layout imported from
    /// [`crate::layout`].
    Record {
        /// The field initializers, in source order.
        fields: Vec<FieldInit>,
    },
    /// `receiver.field_name` — a record field projection (P2.2). Since LC3 a
    /// projection off a frame record desugars to a [`Load`](ExprKind::Load) in
    /// the pass, and since LC4 a projection off an indexed list-literal
    /// element does too; this node survives **only** over the mock-state
    /// region and region-list receivers (`s.count`, `s.entries[0].message` —
    /// E3/E5), which read through a codegen-owned global handle.
    FieldAccess {
        /// The receiver expression (`r` in `r.f`).
        receiver: ExprId,
        /// The projected field's interned name (`f` in `r.f`).
        field_name: Symbol,
    },
    /// A `[e, …]` list-literal construction (P2.4), elements in source order.
    /// **Mock residue since LC4**: the pass desugars every list literal in a
    /// block-rooted body to [`Alloc`](ExprKind::Alloc) + strided `Store`s;
    /// this node survives only as a mock `state { }` field-initializer body's
    /// bare root, which codegen's region init consumes whole (element count →
    /// the header `len`, elements → the region buffer).
    List {
        /// The element initializers, in source order.
        elements: Vec<ExprId>,
    },
    /// `receiver[index]` — an index-read (P2.4). **Mock residue since LC4**:
    /// an index off a list literal desugars to `Offset` + `Load` in the pass;
    /// this node survives only over a mock-region `List` field receiver
    /// (`s.items[i]` — E3/E4), read through the codegen-owned global handle.
    Index {
        /// The indexed receiver expression (`xs` in `xs[i]`).
        receiver: ExprId,
        /// The index expression (`i` in `xs[i]`).
        index: ExprId,
    },
    /// A **list mutation** on a mock-state list field (E4) — the lowered form
    /// of the `receiver.append(elem)` / `receiver.clear()` method-call sugar.
    /// The pass classifies the method name (it holds the interned names; see
    /// [`crate::ListMethods`]) so codegen dispatches on the enum alone.
    ListMutate {
        /// The receiver expression — the mutated list field.
        receiver: ExprId,
        /// Which in-place mutation this is.
        method: ListMethod,
        /// The non-receiver argument expressions: one element for `append`,
        /// none for `clear`.
        args: Vec<ExprId>,
    },
    /// The base address of a named, writable, zero-initialized program-global
    /// cell — one per `symbol`, `Linkage::Local`, defined by codegen on first
    /// touch. Carries the cell's identity as DATA, so codegen stays generic
    /// (never switching on which cell). The three cell laws lower to this —
    /// raise ([`crate::raise_cell`]), arena ([`crate::arena_cell`]), test
    /// ([`crate::test_cell`]); `symbol`/`size` are each law's `SYMBOL`/`SIZE`.
    CellBase {
        /// The cell's `Linkage::Local` object symbol (a law's `SYMBOL`).
        symbol: &'static str,
        /// The cell's total byte size (a law's `SIZE`).
        size: u32,
    },
    /// A HIR form not yet lowered. Still spanned, so the projection holds and
    /// nothing is silently dropped; a later slice adds the real desugaring.
    Unsupported,
}

/// Which in-place list mutation an [`ExprKind::ListMutate`] performs (slice E4).
/// The pass resolves the method **name** (an interned [`Symbol`]) into this
/// enum, so codegen reads only the variant — the name never leaves lowering.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListMethod {
    /// `receiver.append(elem)` — append one element, growing the list's arena
    /// buffer and advancing its header `len`.
    Append,
    /// `receiver.clear()` — empty the list, resetting its header `len` to `0`.
    Clear,
}

/// The **declared signature** of an [`ExprKind::CallIndirect`] (LC7): the
/// callee's parameter and return word shapes in the [`ValueRepr`] value law,
/// fixed at the call site (a pointer carries no signature at runtime — the
/// declaration IS the contract, exactly Cranelift's `call_indirect` shape).
/// Codegen maps each repr to its Cranelift type list mechanically; nothing is
/// re-derived. `ret: None` is a `Unit` callee (no return value).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IndirectSig {
    /// The parameter word shapes, in order (a multi-word repr — a `String`
    /// pair, a closure pair — occupies its word count in the flat ABI list).
    pub params: Vec<ValueRepr>,
    /// The return word shape, or `None` for a `Unit` callee.
    pub ret: Option<ValueRepr>,
}

/// One `name: value` field initializer inside an [`ExprKind::Record`] literal —
/// the interned field name and its value expression's [`ExprId`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FieldInit {
    /// The field's interned name (`f` in `f: v`).
    pub name: Symbol,
    /// The field's value expression.
    pub value: ExprId,
}

/// One basic block: its parameters (synthetic locals codegen binds the
/// Cranelift block-param values into), its straight-line statements, and its
/// [`Terminator`]. The `span` is the source region the block desugared from
/// (the projection for terminator-level errors).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BlockData {
    /// The block's parameters, each a synthetic [`LocalId`]. Populated by the
    /// [`Terminator::Jump`] args of the block's predecessors (a `match` merge
    /// block has one — the match's value); empty for every other block.
    pub params: Vec<LocalId>,
    /// The block's statements, in order.
    pub stmts: Vec<Stmt>,
    /// How the block ends. Every block is terminated — the builder enforces it.
    pub terminator: Terminator,
    /// The source span of the region this block lowered from.
    pub span: Span,
}

/// How a [`BlockData`] ends. Codegen maps each variant onto exactly one
/// Cranelift terminator (`jump` / `brif` / the entry wrapper's return shape /
/// `trap`) — mechanical, no per-feature decision.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Terminator {
    /// Unconditional jump, passing one scalar word per target block param.
    Jump {
        /// The target block.
        block: BlockId,
        /// The argument values, one per target param, in order.
        args: Vec<ExprId>,
    },
    /// Two-way conditional on an `i8` `Bool` value. Branch edges carry no
    /// arguments (values that must cross a branch ride in locals).
    Branch {
        /// The `Bool` condition.
        cond: ExprId,
        /// Taken when the condition is non-zero.
        then_block: BlockId,
        /// Taken when the condition is zero.
        else_block: BlockId,
    },
    /// Function return. `Some` carries the body's tail value expression — the
    /// entry wrapper decides whether it is a value (a `-> Int` main, a
    /// value-returning user fn) or an effect-position tail (a `-> Unit` body's
    /// trailing call), exactly as the pre-LC2 walkers did.
    Return(Option<ExprId>),
    /// The impossible fallthrough of an exhaustive no-catch-all `match` (TY7 /
    /// E0719 proved the tag set covered). Emits a trap so the CFG stays
    /// well-formed; never taken.
    Trap,
}

/// One lowered Floor IR body — a function body or a `const` initializer: a CFG
/// of [`BlockData`]s (entry = [`Body::entry`], always the first block) over a
/// flat expression arena. Per-node info lives in [`ExprId`]-keyed side-tables
/// (the [`ck_types::TypeckResults`] pattern): the **source span** on each node
/// (the projection invariant), the **computed type** in `types`, the MA1.2
/// loop **alloc factor** in `alloc_factors`. Immutable after lowering.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Body {
    exprs: Vec<Expr>,
    blocks: Vec<BlockData>,
    types: HashMap<ExprId, Ty>,
    alloc_factors: HashMap<ExprId, u64>,
    /// The settled scalar-leaf snapshot (`slice_primitives` Step 3).
    leafs: ck_hir::LeafReprs,
}

impl Body {
    /// The expression node behind an [`ExprId`].
    ///
    /// # Panics
    /// Panics if `id` was not allocated for this body.
    #[must_use]
    pub fn expr(&self, id: ExprId) -> &Expr {
        &self.exprs[id.0 as usize]
    }

    /// The body's entry block — always the first block.
    #[must_use]
    pub const fn entry(&self) -> BlockId {
        BlockId(0)
    }

    /// The body's blocks, in emission order (entry first; only a loop
    /// back-edge targets an earlier block).
    #[must_use]
    pub fn blocks(&self) -> &[BlockData] {
        &self.blocks
    }

    /// The block behind a [`BlockId`].
    ///
    /// # Panics
    /// Panics if `id` was not created for this body.
    #[must_use]
    pub fn block(&self, id: BlockId) -> &BlockData {
        &self.blocks[id.0 as usize]
    }

    /// The computed type recorded for `id`, if any. The run / test / actor
    /// paths lower with real per-body [`ck_types::TypeckResults`] (LC1); a
    /// `None` means the source side-table had no entry for the HIR node this
    /// one lowered from (the mock sliver), or the node was synthesized with no
    /// derivable type.
    #[must_use]
    pub fn type_of(&self, id: ExprId) -> Option<&Ty> {
        self.types.get(&id)
    }

    /// Every expression node in allocation order — for walking the whole body
    /// (the arena-footprint / callee-discovery / dispatch walks) and for
    /// asserting the projection (every node carries a real span).
    pub fn iter(&self) -> impl Iterator<Item = &Expr> {
        self.exprs.iter()
    }

    /// The body's single trailing **value** expression, when the body is one
    /// straight-line value: exactly one block, no params, no statements, ending
    /// in `Return(Some(v))`. The shape a mock `state { }` field initializer
    /// lowers to; `None` for anything else (the caller then rejects honestly).
    #[must_use]
    pub fn value_root(&self) -> Option<ExprId> {
        match self.blocks.as_slice() {
            [one] if one.params.is_empty() && one.stmts.is_empty() => match one.terminator {
                Terminator::Return(Some(v)) => Some(v),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether the body is the empty block — no statements, no value (the shape
    /// an empty `spawn {}` lowers to). Such a body runs nothing, so the actor
    /// path keeps its trivial null-pointer behavior.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        matches!(
            self.blocks.as_slice(),
            [one] if one.params.is_empty()
                && one.stmts.is_empty()
                && one.terminator == Terminator::Return(None)
        )
    }
}
