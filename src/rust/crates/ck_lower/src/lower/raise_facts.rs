//! LC10's fact tables + scope bookkeeping types — split from `raise_lower`
//! (the pass half) to stay under the R3 per-file line-count cap.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ck_hir::{Arity, ExprId as HirExprId, FnId, IntOp, LocalId, OpId, TypeId};
use ck_span::Span;

use crate::floor_ir::BlockId;
use crate::layout::RecordLayout;

/// The driver-settled raise facts (`ck_lower` holds no interner — the
/// `VariantFacts` pattern): which effect ops are `Panic::raise`, which fns
/// may (transitively) raise, which floor leaves perform an integer operation
/// that can refuse, and the per-type tag / name / frame facts.
///
/// A call to a may-raise fn or operation is followed by the cell check
/// wherever it stands (ruling R21). An integer leaf is guarded where it stands
/// instead ([`Self::int_leaf`], ruling R22), and a fn whose body reaches one
/// may raise.
///
/// The [`Default`] table is **inert**: raise calls lower as plain calls
/// (codegen rejects them honestly, the pre-LC10 behavior) and `trap`
/// statements stay [`StmtKind::Unsupported`] — the mock / test / mem paths
/// keep their honest failures.
#[derive(Debug, Default, Clone)]
pub struct RaiseFacts {
    raise_ops: HashSet<OpId>,
    types: HashMap<TypeId, ErrTypeFacts>,
    may_raise: HashSet<FnId>,
    /// Effect operations whose dispatched provider may raise: a call to one
    /// gets the post-call check a call to a may-raise `fn` gets.
    may_raise_ops: HashSet<OpId>,
    /// The floor leaves the integer guard stands in front of: an operation
    /// that can refuse (`iadd`, `ishl`, …), or a conversion (`ireduce`, …).
    int_leaves: HashMap<FnId, IntLeaf>,
}

/// What a guarded floor leaf does: an integer operation, whose refusals are
/// [`IntOp::refusals`], or a conversion, which refuses a value its result type
/// does not hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntLeaf {
    /// `iadd`, `ineg`, `sdiv`, `ishl`, …
    Op(IntOp, Arity),
    /// `ireduce`, `sextend`, `uextend`.
    Convert,
}

impl RaiseFacts {
    /// An empty (inert) table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an op resolved (by name, by the driver) as `Panic::raise`.
    pub fn insert_raise_op(&mut self, op: OpId) {
        self.raise_ops.insert(op);
    }

    /// Register one nominal type's raise facts.
    pub fn insert_type(&mut self, id: TypeId, facts: ErrTypeFacts) {
        self.types.insert(id, facts);
    }

    /// Register a fn that may (transitively) raise.
    pub fn insert_may_raise(&mut self, f: FnId) {
        self.may_raise.insert(f);
    }

    /// Register an effect operation whose dispatched provider may raise.
    pub fn insert_may_raise_op(&mut self, op: OpId) {
        self.may_raise_ops.insert(op);
    }

    /// Register a floor leaf the integer guard stands in front of.
    pub fn insert_int_leaf(&mut self, leaf: FnId, what: IntLeaf) {
        self.int_leaves.insert(leaf, what);
    }

    /// Whether the table is inert — no `Panic::raise` op AND no may-raise fn
    /// was registered, so LC10 lowering stays out of the way entirely. A
    /// module that raises nothing itself but calls a may-raise fn from
    /// another module (`MA3a`: an app's `Mailbox::enqueue` call) is NOT inert:
    /// its call sites need the post-call cell check, and a `trap` around
    /// such a call must register.
    #[must_use]
    pub fn is_inert(&self) -> bool {
        self.raise_ops.is_empty() && self.may_raise.is_empty() && self.may_raise_ops.is_empty()
    }

    pub(super) fn is_raise_op(&self, op: OpId) -> bool {
        self.raise_ops.contains(&op)
    }

    pub(super) fn fn_may_raise(&self, f: FnId) -> bool {
        self.may_raise.contains(&f)
    }

    pub(super) fn op_may_raise(&self, op: OpId) -> bool {
        self.may_raise_ops.contains(&op)
    }

    /// What the guarded floor leaf `f` does, when it is one.
    pub(super) fn int_leaf(&self, f: FnId) -> Option<IntLeaf> {
        self.int_leaves.get(&f).copied()
    }

    pub(super) fn type_facts(&self, id: TypeId) -> Option<&ErrTypeFacts> {
        self.types.get(&id)
    }
}

/// One nominal type's raise facts: its global runtime tag (distinct from the
/// per-union P2.3 discriminant — this one identifies the *type* across the
/// whole program), its display name (for the crash report / meta event), the
/// tag set a `trap` binder of this type matches (itself, or a `data` group's
/// variants), and — for a record — the declaration-order frame layout both
/// the raise-site copy-in and the trap-side copy-out use.
#[derive(Debug, Clone)]
pub struct ErrTypeFacts {
    /// The type's global tag (`TypeId + 1`; `0` is the cell's "clear" value).
    pub tag: i64,
    /// The type's display name.
    pub name: Box<str>,
    /// The tags a `trap` binder declared with this type intercepts.
    pub match_tags: Vec<i64>,
    /// How a value of this type crosses the raise cell.
    pub shape: ErrValueShape,
}

/// The **crash-trail** facts one body lowers with (`plan_call_stack.md` §2.2,
/// ruling #46 (2)) — the driver-settled half of the trail, exactly as
/// [`RaiseFacts`] is the driver-settled half of the raise.
///
/// Two facts, because the pass can derive neither:
///
/// - `capacity` is a **program** fact — the unit's maximum call depth in
///   frames, folded by `ck_types::trail_depth` over the closure-wide call
///   graph. It sizes the cell ([`crate::raise_cell::size_for`]) and bounds
///   every append. `0` disables the trail entirely (see the field).
/// - `fn_site` is a **per-body** fact — where the function being lowered is
///   declared. `ck_lower` is handed one HIR body and no declaration, so the
///   span comes in from the driver, which holds the CST. A **span**, never a
///   name: ruling #46 (3) keeps strings out of the binary.
#[derive(Debug, Clone, Copy, Default)]
pub struct TrailFacts {
    /// The trail's derived `Ring` capacity in frames. `0` is the honest
    /// answer for a unit whose depth is not provable and for an actor unit
    /// (whose handler roots arrive with `plan_call_stack` Stage 4) — every
    /// append then compiles to nothing at all.
    pub capacity: u32,
    /// The declaration-name span of the function this body belongs to.
    /// `None` for a lowered body with no user declaration (an entry shell, a
    /// synthesized wrapper); the body's root span stands in.
    pub fn_site: Option<Span>,
    /// The fn this body is, when the driver knows it: a guard the lowering
    /// emits in a fn the may-raise closure left out is an error
    /// ([`crate::LowerError::GuardOutsideMayRaise`]).
    pub fn_id: Option<FnId>,
}

impl TrailFacts {
    /// The facts for one body: the unit's capacity and where this function is
    /// declared (`None` for a body with no user declaration).
    #[must_use]
    pub const fn for_body(capacity: u32, fn_site: Option<Span>) -> Self {
        Self {
            capacity,
            fn_site,
            fn_id: None,
        }
    }

    /// These facts for the fn `fn_id`, whose guards the closure must cover.
    #[must_use]
    pub const fn of_fn(self, fn_id: FnId) -> Self {
        Self {
            fn_id: Some(fn_id),
            ..self
        }
    }
}

/// How an error value of one type crosses the raise cell (driver-decided,
/// from the declaration).
#[derive(Debug, Clone)]
pub enum ErrValueShape {
    /// One immediate word — a bare-variant tag (P2.3) or an all-bare group.
    Word,
    /// A record copied field-by-field under this declaration-order frame plan
    /// (`Int`/`String` fields fitting the cell's payload area).
    Record(Arc<RecordLayout>),
    /// No lowerable value shape yet (a mixed-union value, a generic parent, a
    /// record outside the frame law) — an honest error at the raise/trap.
    Inexpressible,
}

/// One lexical scope's LC10 events, in registration order.
#[derive(Default)]
pub(super) struct RaiseScope {
    pub(super) events: Vec<ScopeEvent>,
}

/// A `defer` or `trap` registered in a scope.
#[derive(Clone)]
pub(super) enum ScopeEvent {
    /// A registered `defer` — the HIR expression re-lowered at each exit.
    Defer(HirExprId, Span),
    /// An installed `trap` handler.
    Trap(TrapSite),
}

/// An installed `trap`: its pre-created handler entry block (filled when the
/// scope finalizes), the tag set it matches (`None` = wildcard), its binder
/// and the binder's materialization shape, and the handler body.
#[derive(Clone)]
pub(super) struct TrapSite {
    pub(super) entry: BlockId,
    pub(super) tags: Option<Vec<i64>>,
    pub(super) binder: Option<LocalId>,
    pub(super) shape: BinderShape,
    pub(super) body: HirExprId,
    pub(super) span: Span,
}

/// How a trap binder materializes from the cell's payload area.
#[derive(Clone)]
pub(super) enum BinderShape {
    /// One word (a bare-variant tag; also the opaque wildcard binder).
    Word,
    /// A record copied out into a fresh frame under this layout.
    Record(Arc<RecordLayout>),
}

/// A snapshot of one propagation step (the scope stack cannot be borrowed
/// while defers lower into the builder).
pub(super) enum PropStep {
    Defer(HirExprId, Span),
    Trap {
        entry: BlockId,
        tags: Option<Vec<i64>>,
    },
}

// (Variant fields of `PropStep` / `ScopeEvent` are read by the sibling
// `raise_lower` / `raise_prop` halves — enum fields inherit the enum's
// visibility, so no per-field annotations are needed.)
