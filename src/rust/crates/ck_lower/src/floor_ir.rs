//! The **Floor IR** — the "how it lowers" owned tree, one stage past the HIR.
//!
//! CST = what we wrote; [HIR](ck_hir) = how it resolves; **Floor IR** = how it
//! lowers; Cranelift IR = how it runs. Each tree has a stable consumer. At F1
//! the Floor IR is deliberately *near-identical* to the HIR: the recursive
//! [`crate::lower_body`] walk is an identity projection (`Lit → Lit`,
//! `Block → Block`, …). The separate IR earns its keep in later slices, which
//! add the desugarings the floor has no primitive for (defer-wrapping, match
//! decision trees, closure capture, monomorphization) — none of which exist
//! yet.
//!
//! PROJECTION INVARIANT (mirrors the HIR's): every Floor IR node carries the
//! source [`Span`] of the HIR node it lowered from, so a downstream type error,
//! panic, or failed assert still points back at real source. A node synthesized
//! by a later desugaring inherits the span of its nearest source ancestor.
//!
//! The leaf payload enums ([`Lit`], [`BinOp`], [`UnOp`], [`Resolution`]) are
//! shared vocabulary, re-exported from [`ck_hir`] rather than re-declared — they
//! carry no lowering decision, so duplicating them would only invite drift. The
//! *tree shape* ([`Expr`] / [`Stmt`] / [`Body`] and their own [`ExprId`]) is
//! Floor IR's own, keeping the two trees structurally independent.

use std::collections::HashMap;

use ck_span::Span;
use ck_types::Ty;

pub use ck_hir::{BinOp, Lit, Resolution, UnOp};
use ck_hir::{LocalId, Symbol};

/// A node in one Floor IR body's expression arena. Scoped to that [`Body`];
/// never compared across bodies. Distinct from [`ck_hir::ExprId`] — the two
/// trees own independent arenas, so a Floor IR id is keyed only against Floor
/// IR side-tables.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ExprId(pub u32);

/// One lowered Floor IR expression node: its [`ExprKind`] and its source
/// [`Span`] (the projection — never absent).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

/// The shape of a lowered Floor IR expression. At F1 the represented forms are
/// exactly the HIR front-end frame (literals, references, calls, binary / unary
/// operators, blocks); every other HIR form lowers to [`ExprKind::Unsupported`],
/// which keeps the tree total and spanned while a later slice grows the real
/// node.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ExprKind {
    /// A literal; its value is read from the node's span (as in the HIR).
    Lit(Lit),
    /// A resolved value reference, carrying the resolver's outcome unchanged.
    Ref(Resolution),
    /// `callee(args…)`.
    Call {
        /// The expression being called.
        callee: ExprId,
        /// The argument expressions, in order.
        args: Vec<ExprId>,
    },
    /// `lhs op rhs` — an arithmetic / comparison / type-algebra binary operator.
    BinaryOp {
        /// The operator.
        op: BinOp,
        /// Left operand.
        lhs: ExprId,
        /// Right operand.
        rhs: ExprId,
    },
    /// `op operand` — a prefix unary operator.
    UnaryOp {
        /// The operator.
        op: UnOp,
        /// The operand.
        operand: ExprId,
    },
    /// A record-construction literal `R { f: e, … }`, fields in source order
    /// (P2.2). The head type is **not** carried: record layout is computed from
    /// the fields' order + representations — the static frame layout law of
    /// `docs/impl/memory-model/arenas.md` (record size = sum of field sizes, at
    /// compile-time-known offsets, no header, no GC).
    Record {
        /// The field initializers, in source order.
        fields: Vec<FieldInit>,
    },
    /// `receiver.field_name` — a record field projection (P2.2). Reads the
    /// value at the field's compile-time offset within the receiver record's
    /// frame layout.
    FieldAccess {
        /// The receiver expression (`r` in `r.f`).
        receiver: ExprId,
        /// The projected field's interned name (`f` in `r.f`).
        field_name: Symbol,
    },
    /// A `[e, …]` list-literal construction (slice P2.4), elements in source
    /// order. The head type is **not** carried: the element **stride** is the
    /// element type's width, computed from the elements' representations —
    /// exactly as [`Record`](ExprKind::Record) computes field widths — and the
    /// buffer is arena-allocated (`ck_rt_alloc`). This is the *growable*
    /// interim list value `(ptr, len, cap)` with `len = cap = count`, reclaimed
    /// wholesale with the actor arena (`docs/impl/memory-model/arenas.md`); the
    /// static-N bounded slot lands with run-path type-checking.
    List {
        /// The element initializers, in source order.
        elements: Vec<ExprId>,
    },
    /// `receiver[index]` — an index-read (slice P2.4). Loads the element at
    /// `buffer_base + index * stride` from the receiver list's arena buffer.
    /// In-bounds only this slice (a designed `Panic::raise(IndexOutOfBounds)` is
    /// R5); out-of-bounds is undefined for now.
    Index {
        /// The indexed receiver expression (`xs` in `xs[i]`).
        receiver: ExprId,
        /// The index expression (`i` in `xs[i]`).
        index: ExprId,
    },
    /// A **list mutation** on a mock-state list field (slice E4) — the lowered
    /// form of the `receiver.append(elem)` / `receiver.clear()` method-call
    /// sugar ([`ck_hir::ExprKind::MethodCall`]). F1 classifies the method name
    /// (which needs the interner) into a [`ListMethod`] here, so codegen — which
    /// has no interner — dispatches on the enum alone. The `receiver` is a bare
    /// sibling reference to the mock's owned `state { }` list field (the
    /// growable interim, `docs/impl/memory-model/arenas.md`), mutated in place
    /// through its `(ptr, len)` header; a method that is neither `append` nor
    /// `clear`, or a receiver that is not such a field, is out of frame and
    /// lowers to [`Unsupported`](ExprKind::Unsupported).
    ListMutate {
        /// The receiver expression — the mutated list field (`xs` in
        /// `xs.append(e)`).
        receiver: ExprId,
        /// Which in-place mutation this is.
        method: ListMethod,
        /// The non-receiver argument expressions: one element for `append`,
        /// none for `clear`.
        args: Vec<ExprId>,
    },
    /// A `{ … }` block: zero or more statements then an optional trailing
    /// (value) expression.
    Block {
        /// The block's statements, in order.
        stmts: Vec<Stmt>,
        /// The trailing value expression, if any.
        tail: Option<ExprId>,
    },
    /// `match <scrutinee> { arm* }` — the **branch primitive** (R2b): a
    /// value-position case analysis over a scalar scrutinee. Codegen evaluates
    /// the scrutinee once, tests each [`MatchArm`] in order, and merges the
    /// selected arm's value through a merge-block parameter (Cranelift blocks +
    /// `brif` + merge param). Exhaustiveness is the front-end's guarantee (TY7 /
    /// E0719) — codegen does not re-check it, but terminates the impossible
    /// no-catch-all fallthrough with a trap so the CFG stays well-formed. Arms
    /// may be bare-variant heads (tag dispatch) and may carry `when` guards
    /// (fall-through — R2d). A pattern kind outside the frame (list / type-assert,
    /// or a variant pattern *with* subpatterns — payload destructuring) lowers
    /// the whole match to [`Unsupported`](ExprKind::Unsupported).
    Match {
        /// The scrutinee expression — a scalar (`Bool` / `Int`), one word.
        scrutinee: ExprId,
        /// The arms, in source order.
        arms: Vec<MatchArm>,
    },
    /// A HIR form not yet lowered by this slice's frame. Still spanned, so the
    /// projection holds and nothing is silently dropped; a later slice replaces
    /// it with the real desugaring.
    Unsupported,
}

/// Which in-place list mutation an [`ExprKind::ListMutate`] performs (slice E4).
/// F1 resolves the method **name** (an interned [`Symbol`]) into this enum, so a
/// later codegen decision reads only the variant — the name never leaves
/// lowering.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListMethod {
    /// `receiver.append(elem)` — append one element, growing the list's arena
    /// buffer and advancing its header `len`.
    Append,
    /// `receiver.clear()` — empty the list, resetting its header `len` to `0`.
    Clear,
}

/// One arm of an [`ExprKind::Match`] (R2b / R2d): its lowered [`ArmPattern`]
/// discriminant, its optional `when` guard, and its body expression. Only what
/// codegen reads is kept — a pattern reduces to a scalar / tag to compare or a
/// catch-all (that may bind) — never the HIR's structural pattern tree
/// (payload destructuring is deferred, see [`ArmPattern::Variant`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MatchArm {
    /// How this arm selects the scrutinee value.
    pub pattern: ArmPattern,
    /// The optional `when` guard (R2d): a runtime `Bool` filter evaluated after
    /// the pattern matches. When it is `false`, matching **falls through to the
    /// next arm** (not to the merge). A guarded arm never counts toward
    /// exhaustiveness (TY7), so a following unguarded cover always exists. The
    /// pattern's binder (if any) is in scope in the guard.
    pub guard: Option<ExprId>,
    /// The arm's body expression.
    pub body: ExprId,
}

/// How a [`MatchArm`] selects — the codegen-facing reduction of the front-end's
/// [`ck_hir::PatternKind`] to the shapes the branch primitive emits (R2b scalar
/// arms + R2d bare-variant arms). A pattern outside this set (list / type-assert /
/// `Rest` / `Other`, or a variant pattern *with* subpatterns — payload
/// destructuring) never reaches here: it takes the whole match to
/// [`ExprKind::Unsupported`] during lowering, so nothing is silently dropped.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ArmPattern {
    /// A literal pattern (`0`, `1`, `true`, `false`) — matched by comparing the
    /// scrutinee against the constant read from `span` (the manifest-read
    /// discipline: the value is not stored on the pattern, exactly as a `Lit`
    /// node's value is recovered from its span). A `Bool` `true`/`false` is
    /// `1`/`0`; every other literal pattern is a base-10 integer.
    Literal {
        /// The source span of the literal pattern text.
        span: Span,
    },
    /// A **bare-variant head** pattern (`Color::Red`, no subpatterns — R2d). A
    /// bare (no-payload) variant value IS its P2.3 integer tag; the arm matches
    /// by comparing the scrutinee's tag to this variant's tag. The tag is not
    /// carried on the pattern (the head `TypeId` is not in the HIR — it is read
    /// off the CST at this `span`): the driver resolves the head to its tag and
    /// threads a span→tag map into codegen (`MatchArmTags`, the `MemTypes`
    /// precedent), which codegen reads by this `span`. A variant pattern *with*
    /// subpatterns (`Some(x)`) is payload destructuring — no payload-variant
    /// layout exists yet (P2.3 is tag-only), so it takes the whole match to
    /// [`ExprKind::Unsupported`] during lowering (`record::project_field` will
    /// destructure the payload when that layout lands).
    Variant {
        /// The source span of the bare-variant head pattern (the CST
        /// `ConsPattern`), the key into the driver's `MatchArmTags` tag map.
        span: Span,
    },
    /// `_` — the residual catch-all, binds nothing, matches anything.
    Wildcard,
    /// A bare identifier binder — the residual catch-all *with* a binder: matches
    /// anything and binds the scrutinee's scalar word into this [`LocalId`] (the
    /// R2a [`crate::codegen`] `LocalSlots`) for the arm body (and its `when`
    /// guard, R2d) to read.
    Binder(LocalId),
}

/// One `name: value` field initializer inside an [`ExprKind::Record`] literal —
/// the interned field name and its value expression's [`ExprId`]. Mirrors
/// [`ck_hir::FieldInit`] minus the diagnostic-only name span: lowering keeps
/// only what codegen reads — the name (to match a projection to its slot) and
/// the value. Not arena-indexed; a field refers to its value by id.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FieldInit {
    /// The field's interned name (`f` in `f: v`).
    pub name: Symbol,
    /// The field's value expression.
    pub value: ExprId,
}

/// One statement inside a Floor IR [`ExprKind::Block`]. Statements are not
/// arena-indexed — only expressions carry an [`ExprId`] and a side-table entry;
/// a statement refers to its expressions by id. Mirrors [`ck_hir::Stmt`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

/// The shape of a Floor IR block statement. The F1 frame mirrors the HIR's
/// `let` / expression / `return` statements; the HIR's `catch` (a raise-handler,
/// a later desugaring target) lowers to [`StmtKind::Unsupported`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StmtKind {
    /// `let <pattern> = <value>;`. Destructuring is a language primitive (R2c):
    /// the [`LetBinding`] is the codegen-facing reduction of the front-end's
    /// irrefutable [`ck_hir::Pattern`] — a simple binder, an irrefutable record
    /// destructure (field-name → binder local), or the pure `[..rest]` whole-list
    /// bind. Anything else lowers to [`LetBinding::Simple`]`(None)`, which codegen
    /// rejects as [`Unsupported`](StmtKind::Unsupported) at run time.
    Let {
        /// How the initializer's value binds — a simple local, a record
        /// destructure, or a `[..rest]` whole-list alias.
        binding: LetBinding,
        /// The initializer expression.
        value: ExprId,
    },
    /// `<expr>;` — an expression evaluated for effect; its value is discarded.
    Expr(ExprId),
    /// `return <expr>?;` — an explicit return, or the bare `return;` shorthand
    /// (`None`).
    Return(Option<ExprId>),
    /// A HIR statement form not yet lowered by this slice's frame (today: the
    /// raise-handling `catch`). Still spanned; a later slice replaces it.
    Unsupported,
}

/// How a [`StmtKind::Let`] binds its initializer's value — the codegen-facing
/// reduction of the front-end's irrefutable [`ck_hir::Pattern`] (R2c). Only the
/// shapes codegen runs are distinguished; a pattern outside this set (a nested
/// destructure, a list-element pattern, a renaming field pattern whose binder
/// name is not the field name) lowers to [`Simple`](LetBinding::Simple)`(None)`,
/// so codegen [`Unsupported`](StmtKind::Unsupported)-rejects it rather than
/// silently mis-binding. The full HIR pattern never crosses into Floor IR — only
/// field-name → local (records) and the rest local (`[..rest]`), the same
/// "lower to what codegen needs" discipline [`ArmPattern`] / [`ListMethod`] follow.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LetBinding {
    /// A simple identifier `let x = e` binds the local; a `_` wildcard (or any
    /// not-yet-lowered pattern) is `None` — evaluated for effect, bound to nothing.
    Simple(Option<LocalId>),
    /// An irrefutable record destructure `let Point { x, y } = r` — each field's
    /// pun binder, projected from the record value's frame at the field's P2.2
    /// offset. Empty is impossible (a zero-field record pattern is a `Simple`).
    Record(Vec<FieldBind>),
    /// The pure `[..rest]` whole-list bind `let [..rest] = xs` — the one
    /// irrefutable list pattern (E0731). `rest` aliases the entire list value; no
    /// per-element work, no new allocation.
    RestList(LocalId),
}

/// One field slot of a [`LetBinding::Record`] destructure: the record field's
/// interned name (to match it to the record value's layout slot) and the
/// [`LocalId`] its pun binder resolved to. Mirrors the field-name → slot match a
/// [`ExprKind::FieldAccess`] projection performs, but writes the projected
/// word(s) into a local instead of reading them in value position.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FieldBind {
    /// The destructured field's interned name (`x` in `Point { x, y }`).
    pub field_name: Symbol,
    /// The local its pun binder resolved to.
    pub local: LocalId,
}

/// One lowered Floor IR body — a function body or a `const` initializer.
/// Expressions live in a flat arena indexed by [`ExprId`]; `root` is the top
/// expression. Per-node info lives in side-tables, mirroring the
/// [`ck_types::TypeckResults`] pattern: the **source span** rides on each
/// [`Expr`] / [`Stmt`] node (the projection invariant), and the **computed
/// type** lives in the `types` map keyed by [`ExprId`]. The arena stays
/// immutable after lowering; downstream passes (F2's Cranelift emit) read the
/// side-tables.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Body {
    exprs: Vec<Expr>,
    root: ExprId,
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

    /// The body's top (root) expression.
    #[must_use]
    pub const fn root(&self) -> ExprId {
        self.root
    }

    /// The computed type recorded for `id`, if any. In the real pipeline the
    /// input [`ck_types::TypeckResults`] is total over the HIR arena, so every
    /// lowered node carries a type; a `None` means the source side-table had no
    /// entry for the HIR node this one lowered from.
    #[must_use]
    pub fn type_of(&self, id: ExprId) -> Option<&Ty> {
        self.types.get(&id)
    }

    /// Every expression node in allocation order — for walking the whole body
    /// and for asserting the projection (every node carries a real span).
    pub fn iter(&self) -> impl Iterator<Item = &Expr> {
        self.exprs.iter()
    }
}

/// Builds a [`Body`]'s expression arena and type side-table during lowering:
/// allocate child nodes first, then their parent, record each node's computed
/// type, then [`finish`](BodyBuilder::finish) with the root. Mirrors
/// [`ck_hir::BodyBuilder`].
#[derive(Debug, Default)]
pub struct BodyBuilder {
    exprs: Vec<Expr>,
    types: HashMap<ExprId, Ty>,
}

impl BodyBuilder {
    /// A fresh, empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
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
    /// type side-table. No-op-safe to call once per node during the walk.
    pub fn record_type(&mut self, id: ExprId, ty: Ty) {
        self.types.insert(id, ty);
    }

    /// Finish the body with `root` as its top expression.
    #[must_use]
    pub fn finish(self, root: ExprId) -> Body {
        Body {
            exprs: self.exprs,
            root,
            types: self.types,
        }
    }
}
