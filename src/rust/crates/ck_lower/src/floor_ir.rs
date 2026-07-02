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
//! - [`ExprKind::IntOp`] / [`ExprKind::UnaryOp`] — integer arithmetic and
//!   comparisons over one-word scalars, a 1:1 map to Cranelift ops.
//! - [`ExprKind::Call`] — a direct call (the callee is a resolved [`Resolution`]
//!   reference; provider dispatch stays a driver-settled map).
//! - The CFG — [`Terminator::Branch`] / [`Terminator::Jump`] + block params —
//!   which the pass desugars a scalar `match` into (a decision tree of tag /
//!   constant compares merging through a block param). There is **no high-level
//!   `Match` node and no nested `Block` node**: the pass flattens every block
//!   and lowers every in-frame `match`; a `match` it cannot desugar is an
//!   honest [`crate::LowerError`], never a half-lowered node.
//!
//! A **transitional high-level tier** remains and retires in LC3–LC5:
//! [`ExprKind::Record`] / [`ExprKind::FieldAccess`] (LC3), [`ExprKind::List`] /
//! [`ExprKind::Index`] / the String-`+` [`ExprKind::BinaryOp`] (LC4), and
//! [`ExprKind::ListMutate`] (with the memory tier). They are ordinary values
//! reachable inside the block-based body; their codegen modules are unchanged.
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
use ck_hir::{LocalId, Symbol};

/// A node in one Floor IR body's expression arena. Scoped to that [`Body`];
/// never compared across bodies. Distinct from [`ck_hir::ExprId`] — the two
/// arenas are independent, so a Floor IR id is keyed only against Floor IR
/// side-tables.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ExprId(pub u32);

/// One basic block in a [`Body`]'s CFG. Blocks are laid out in emission order:
/// a [`Terminator::Jump`] / [`Terminator::Branch`] only ever targets a block
/// with a higher id (the pass builds no back-edges yet — loops are LC9), so a
/// block's params are always populated by an earlier block's jump.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct BlockId(pub u32);

/// One lowered Floor IR expression node: its [`ExprKind`] and its source
/// [`Span`] (the projection — never absent).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

/// An immediate scalar constant — the value is **on the node** (folded from
/// source by the pass), never re-read from a span downstream.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ConstVal {
    /// One `i64` word — a parsed `Int` literal, or a bare-variant tag the pass
    /// folded from the driver's [`crate::MatchArmTags`] map.
    Int(i64),
    /// One `i8` word (`0` / `1`) — a `Bool` pattern constant (`true` / `false`
    /// arms compare against the scrutinee's `i8` comparison result).
    Bool(bool),
    /// A `String` literal's decoded (escape-processed) text. Codegen defines it
    /// as read-only data and materializes the `(ptr, len)` pair.
    Str(Box<str>),
}

/// The closed integer-operator set of the primitive scalar tier — exactly the
/// ops that map 1:1 onto a Cranelift instruction (`iadd` / `isub` / `imul` /
/// `icmp`). The pass folds a typed-scalar HIR `BinaryOp` into this; an operator
/// outside the set (or over non-scalar / untyped operands) stays the
/// transitional [`ExprKind::BinaryOp`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IntBinOp {
    Add,
    Sub,
    Mul,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

/// The shape of a lowered Floor IR expression: the LC2 primitive scalar tier
/// (`Const` / `IntOp` / `UnaryOp` / `Call` / `Ref`), plus the transitional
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
    /// `a op b` over one-word integer scalars — arithmetic or comparison,
    /// emitted as a single Cranelift op (see [`IntBinOp`]).
    IntOp {
        /// The operator.
        op: IntBinOp,
        /// Left operand.
        a: ExprId,
        /// Right operand.
        b: ExprId,
    },
    /// `op operand` — a prefix unary operator.
    UnaryOp {
        /// The operator.
        op: UnOp,
        /// The operand.
        operand: ExprId,
    },
    /// **Transitional** (retires in LC4): a binary operator the pass could not
    /// prove integer-scalar — the `String`-`+` concatenation, a `String` `==`
    /// (byte compare), and any operator in a body lowered without types (the
    /// mock sliver), which codegen still dispatches by operand shape.
    BinaryOp {
        /// The operator.
        op: BinOp,
        /// Left operand.
        lhs: ExprId,
        /// Right operand.
        rhs: ExprId,
    },
    /// A record-construction literal `R { f: e, … }`, fields in source order
    /// (P2.2). Transitional (LC3): codegen computes the frame layout from the
    /// fields' order + representations — the static frame layout law of
    /// `docs/impl/memory-model/arenas.md`.
    Record {
        /// The field initializers, in source order.
        fields: Vec<FieldInit>,
    },
    /// `receiver.field_name` — a record field projection (P2.2). Transitional
    /// (LC3): reads the value at the field's compile-time offset within the
    /// receiver record's frame layout.
    FieldAccess {
        /// The receiver expression (`r` in `r.f`).
        receiver: ExprId,
        /// The projected field's interned name (`f` in `r.f`).
        field_name: Symbol,
    },
    /// A `[e, …]` list-literal construction (P2.4), elements in source order.
    /// Transitional (LC4): the element stride is computed from the elements'
    /// representations and the buffer is arena-allocated (`ck_rt_alloc`) — the
    /// growable interim `(ptr, len, cap)` value.
    List {
        /// The element initializers, in source order.
        elements: Vec<ExprId>,
    },
    /// `receiver[index]` — an index-read (P2.4). Transitional (LC4): loads the
    /// element at `buffer_base + index * stride`.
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
    /// A HIR form not yet lowered by the LC2 frame. Still spanned, so the
    /// projection holds and nothing is silently dropped; a later slice replaces
    /// it with the real desugaring.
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

/// One `name: value` field initializer inside an [`ExprKind::Record`] literal —
/// the interned field name and its value expression's [`ExprId`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FieldInit {
    /// The field's interned name (`f` in `f: v`).
    pub name: Symbol,
    /// The field's value expression.
    pub value: ExprId,
}

/// One straight-line statement inside a [`BlockData`]. Statements are not
/// arena-indexed — only expressions carry an [`ExprId`]; a statement refers to
/// its expressions by id.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

/// The shape of a Floor IR block statement. Control flow never appears here —
/// it lives in the block [`Terminator`]s; a HIR statement outside the frame
/// (the raise-handling `catch`, an explicit `return` — non-local control, LC10)
/// lowers to [`StmtKind::Unsupported`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StmtKind {
    /// `let <pattern> = <value>;` — bind the initializer's value word(s) into
    /// local slot(s) (R2a simple / R2c destructure). Also the pass's synthetic
    /// binds: a match scrutinee is evaluated once into a synthetic local here.
    Let {
        /// How the initializer's value binds.
        binding: LetBinding,
        /// The initializer expression.
        value: ExprId,
    },
    /// `<expr>;` — an expression evaluated for effect; its value is discarded.
    Expr(ExprId),
    /// A HIR statement form not yet lowered (the raise-handling `catch`, an
    /// explicit `return` — LC10 non-local control). Still spanned; codegen
    /// rejects it honestly.
    Unsupported,
}

/// How a [`StmtKind::Let`] binds its initializer's value — the codegen-facing
/// reduction of the front-end's irrefutable [`ck_hir::Pattern`] (R2c). Only the
/// shapes codegen runs are distinguished; a pattern outside this set lowers to
/// [`Simple`](LetBinding::Simple)`(None)`, which codegen rejects rather than
/// silently mis-binding.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LetBinding {
    /// A simple identifier `let x = e` binds the local; a `_` wildcard (or any
    /// not-yet-lowered pattern) is `None` — codegen rejects it.
    Simple(Option<LocalId>),
    /// An irrefutable record destructure `let Point { x, y } = r` — each field's
    /// pun binder, projected from the record value's frame at the field's P2.2
    /// offset. Empty is impossible (a zero-field record pattern is a `Simple`).
    Record(Vec<FieldBind>),
    /// The pure `[..rest]` whole-list bind `let [..rest] = xs` — the one
    /// irrefutable list pattern (E0731). `rest` aliases the entire list value.
    RestList(LocalId),
}

/// One field slot of a [`LetBinding::Record`] destructure: the record field's
/// interned name and the [`LocalId`] its pun binder resolved to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FieldBind {
    /// The destructured field's interned name (`x` in `Point { x, y }`).
    pub field_name: Symbol,
    /// The local its pun binder resolved to.
    pub local: LocalId,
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
/// flat expression arena. Per-node info lives in side-tables, mirroring the
/// [`ck_types::TypeckResults`] pattern: the **source span** rides on each node
/// (the projection invariant), the **computed type** in the `types` map keyed
/// by [`ExprId`]. The arena stays immutable after lowering; downstream passes
/// (codegen, the arena-footprint walk) read it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Body {
    exprs: Vec<Expr>,
    blocks: Vec<BlockData>,
    types: HashMap<ExprId, Ty>,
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

    /// The body's blocks, in emission order (the entry first; a jump only ever
    /// targets a later block).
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

/// Builds a [`Body`]'s expression arena, CFG, and type side-table during
/// lowering: allocate child nodes first, then their parent; create blocks, push
/// statements, and terminate each; then [`finish`](BodyBuilder::finish). The
/// builder creates the entry block itself, so a fresh builder is immediately
/// usable with [`BodyBuilder::entry`].
#[derive(Debug)]
pub struct BodyBuilder {
    exprs: Vec<Expr>,
    blocks: Vec<DraftBlock>,
    types: HashMap<ExprId, Ty>,
}

/// A block under construction: its terminator is absent until
/// [`BodyBuilder::terminate`] sets it (exactly once).
#[derive(Debug)]
struct DraftBlock {
    params: Vec<LocalId>,
    stmts: Vec<Stmt>,
    terminator: Option<Terminator>,
    span: Span,
}

impl BodyBuilder {
    /// A fresh builder with its entry block created (spanned `entry_span` — the
    /// body's root span).
    #[must_use]
    pub fn new(entry_span: Span) -> Self {
        let mut b = Self {
            exprs: Vec::new(),
            blocks: Vec::new(),
            types: HashMap::new(),
        };
        let _ = b.create_block(entry_span);
        b
    }

    /// The entry block's id (always the first block).
    #[must_use]
    pub const fn entry(&self) -> BlockId {
        BlockId(0)
    }

    /// Allocate an expression node, returning its [`ExprId`].
    ///
    /// # Panics
    /// Panics if the expression id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc(&mut self, kind: ExprKind, span: Span) -> ExprId {
        let id = ExprId(
            u32::try_from(self.exprs.len()).expect("ck_lower: ExprId space exhausted (> u32::MAX)"),
        );
        self.exprs.push(Expr { kind, span });
        id
    }

    /// Record the computed type of an already-allocated node into the body's
    /// type side-table.
    pub fn record_type(&mut self, id: ExprId, ty: Ty) {
        self.types.insert(id, ty);
    }

    /// Create a new, empty, unterminated block spanned `span`.
    ///
    /// # Panics
    /// Panics if the block id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn create_block(&mut self, span: Span) -> BlockId {
        let id = BlockId(
            u32::try_from(self.blocks.len())
                .expect("ck_lower: BlockId space exhausted (> u32::MAX)"),
        );
        self.blocks.push(DraftBlock {
            params: Vec::new(),
            stmts: Vec::new(),
            terminator: None,
            span,
        });
        id
    }

    /// Append a block parameter (a synthetic local) to `block`.
    ///
    /// # Panics
    /// Panics if `block` was not created by this builder.
    pub fn add_param(&mut self, block: BlockId, local: LocalId) {
        self.blocks[block.0 as usize].params.push(local);
    }

    /// Append a statement to `block`.
    ///
    /// # Panics
    /// Panics if `block` was not created by this builder or is already
    /// terminated (statements never follow a terminator).
    pub fn push_stmt(&mut self, block: BlockId, stmt: Stmt) {
        let draft = &mut self.blocks[block.0 as usize];
        assert!(
            draft.terminator.is_none(),
            "ck_lower: statement pushed after a block terminator"
        );
        draft.stmts.push(stmt);
    }

    /// Set `block`'s terminator (exactly once).
    ///
    /// # Panics
    /// Panics if `block` was not created by this builder or is already
    /// terminated.
    pub fn terminate(&mut self, block: BlockId, terminator: Terminator) {
        let draft = &mut self.blocks[block.0 as usize];
        assert!(
            draft.terminator.is_none(),
            "ck_lower: block terminated twice"
        );
        draft.terminator = Some(terminator);
    }

    /// Whether `block` already has a terminator.
    #[must_use]
    pub fn is_terminated(&self, block: BlockId) -> bool {
        self.blocks[block.0 as usize].terminator.is_some()
    }

    /// Finish the body.
    ///
    /// # Panics
    /// Panics if any block is unterminated — the pass terminates every block it
    /// creates, so an unterminated block is a lowering bug, not a user error.
    #[must_use]
    pub fn finish(self) -> Body {
        let blocks = self
            .blocks
            .into_iter()
            .map(|d| BlockData {
                params: d.params,
                stmts: d.stmts,
                terminator: d.terminator.expect("ck_lower: unterminated Floor IR block"),
                span: d.span,
            })
            .collect();
        Body {
            exprs: self.exprs,
            blocks,
            types: self.types,
        }
    }
}
