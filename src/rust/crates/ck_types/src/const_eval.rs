//! The **const-evaluation engine** — folds a symbolic value expression
//! ([`ConstExpr`]) over an impl-head parameter binding into a concrete `u64`,
//! by routing through the language exactly as the runtime would: an operator's
//! method (`+` → `add`) → the coherence-selected impl body (`Floor::iadd(a, b)`)
//! → the floor opcode leaf (`intrinsic.iadd`) → the one sanctioned per-opcode
//! fold table. No operator glyph, trait name, or type name is ever matched in
//! Rust: the engine keys only on the method [`Symbol`]s coherence resolves and
//! the opcode strings the leaf-fold table folds (both content, not compiler
//! knowledge — enforced by the architecture test).
//!
//! Deliberately the seed of the later general const-evaluator (`plan_literals`
//! §5): the shape extends to `??` / `if` / `match` / constructors, but only
//! literals, parameter references, and method calls resolving to impl bodies /
//! floor leaves are built for now (the closed foldable set).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ck_hir::{
    Arity, Body, ExprId, ExprKind, FnId, IntOp, IntRefusal, Interner, ItemRef, LeafRepr, LocalId,
    Resolution, Symbol, TypeId, fold_int, fold_neg,
};
use ck_span::Span;

use crate::Ty;
use crate::bounded_eval_model::{CallScalar, leaf_op};
use crate::coherence::ProjectCoherenceTable;
use crate::coherence_key::SlotKey;
use crate::const_value::{ConstExpr, ConstValue};
use crate::prepared_body::{BodyFacts, Entry, PreparedBody, SlotTable, prepare_body};
use crate::trait_methods::TraitMethodTable;

/// The maximum body-interpreter recursion depth — the bounded-everything cap
/// over the fold chain (`add` impl body → `Floor::iadd` leaf is depth 2). Over
/// it → [`ConstEvalErr::Unresolvable`].
const MAX_FOLD_DEPTH: u32 = 32;

/// The lowered bodies + floor opcodes the const-eval engine folds through,
/// gathered project-globally (across every page) so a cross-page impl / floor
/// body is reachable during checking. Built by the check harness and threaded
/// into the walker; owned data (no borrow into the pages), so it threads as a
/// single reference with no lifetime churn.
///
/// The three [`FnId`]-keyed captures below are [`BTreeMap`]s, not `HashMap`s,
/// because [`ConstEvalBodies::prepare`] **sweeps their keys to mint slot ids**.
/// A `HashMap` sweep runs in `RandomState` order — a different order in every
/// process (probed: the same `ckc check` minted a differently-permuted 629-slot
/// table on every run) — so slot ids would be assigned by hash order. Slots are
/// pure identities today (nothing iterates [`ConstEvalBodies::entries`]; it is
/// only ever indexed), so no emitted byte moved; a `BTreeMap` keeps it that way
/// by construction rather than by that argument holding forever. [`FnId`] is a
/// dense allocation index minted sequentially by `Interner::alloc_fn` as the
/// loader walks pages in source order, so ascending-key order is stable across
/// processes — the genuinely deterministic origin, never a hash.
#[derive(Debug, Default)]
pub struct ConstEvalBodies {
    /// Each reachable fn's lowered HIR body (the `add` impl's `Floor::iadd(a,
    /// b)`), interpreted on demand.
    bodies: BTreeMap<FnId, Body>,
    /// Each floor-intrinsic fn's opcode (`Floor::iadd` → `"iadd"`), read from
    /// its `= intrinsic.<opcode>` body — the leaf the fold bottoms at.
    opcodes: BTreeMap<FnId, String>,
    /// Each interpretable fn's originating file source, so the bounded
    /// evaluator ([`crate::bounded_eval`]) can read a `Lit` / literal-pattern's
    /// value from its span (the HIR records only the `Lit` *kind*; the value is
    /// the span's text). Keyed by [`FnId`]; a fn whose body spans no read
    /// literal simply never indexes it.
    srcs: BTreeMap<FnId, Arc<str>>,
    /// Per-fn method-call resolution: within fn `F`, the `MethodCall` at
    /// [`ExprId`] `e` dispatches to impl-method [`FnId`] `t`. The type checker
    /// resolves each call (`resolved_method` → `impl_method`); the bounded
    /// evaluator reads it to interpret `a + b` (a data-last `MethodCall`)
    /// through the selected `add` impl. Empty for the size-arith fold path,
    /// which never interprets a `MethodCall`.
    method_targets: HashMap<FnId, HashMap<ExprId, FnId>>,
    /// Per-fn floor-leaf scalars: within fn `F`, the floor-leaf `Call` at
    /// [`ExprId`] `e` (`Floor::load::<u8>`, `Floor::iadd::<i64>`,
    /// `Floor::address_at`) runs at scalar `s`. A memory leaf moves
    /// `s.repr.byte_width()` bytes; an integer leaf's exact result must be a
    /// value of `s`. The HIR `Call` node carries no turbofish.
    call_scalars: HashMap<FnId, HashMap<ExprId, CallScalar>>,
    /// Per-fn annotated-`let` conversions: within fn `F`, the `let` whose
    /// value is [`ExprId`] `e` carries it into scalar `s` (from `s.operand`).
    slot_scalars: HashMap<FnId, HashMap<ExprId, CallScalar>>,
    /// Per-fn variant-arm heads: within fn `F`, the variant match-arm pattern
    /// at [`Span`] `s` names variant [`TypeId`] `t`. The head is read off the
    /// CST (`read_variant_pattern_head`) — it is not in the HIR pattern — so
    /// the evaluator can test a `Some`/`None` scrutinee against an arm.
    variant_heads: HashMap<FnId, HashMap<Span, TypeId>>,
    /// The **prepared** form, built by [`Self::prepare`] once every body and
    /// every settled fact is in: one [`Entry`] per callee slot, holding that
    /// fn's leaf opcode and/or its prepared body. Empty until then — a provider
    /// that is only ever folded through ([`Self::inline_leaf`], the
    /// size-arithmetic engine) never pays for it.
    entries: Vec<Entry>,
    /// Each fn's slot into [`Self::entries`] — consulted once, to enter a
    /// top-level call; every callee inside a prepared body already carries its
    /// slot, so interpretation performs no lookup at all.
    slots: SlotTable,
}

impl ConstEvalBodies {
    /// A fresh, empty provider.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a fn's lowered body (a non-intrinsic body reached during folding).
    pub fn insert_body(&mut self, fn_id: FnId, body: Body) {
        self.bodies.insert(fn_id, body);
    }

    /// Record a floor-intrinsic fn's opcode (`Floor::iadd` → `"iadd"`).
    pub fn insert_opcode(&mut self, fn_id: FnId, opcode: String) {
        self.opcodes.insert(fn_id, opcode);
    }

    /// Record fn `fn_id`'s originating file source (shared by every fn lowered
    /// from the same page, so an `Arc` is cloned rather than the text copied).
    pub fn insert_src(&mut self, fn_id: FnId, src: Arc<str>) {
        self.srcs.insert(fn_id, src);
    }

    /// Record that the `MethodCall` at `call` inside fn `fn_id` dispatches to
    /// impl-method `target` (the type checker's resolution).
    pub fn insert_method_target(&mut self, fn_id: FnId, call: ExprId, target: FnId) {
        self.method_targets
            .entry(fn_id)
            .or_default()
            .insert(call, target);
    }

    /// Record that the floor-leaf `Call` at `call` inside fn `fn_id` runs at
    /// `scalar`.
    pub fn insert_call_scalar(&mut self, fn_id: FnId, call: ExprId, scalar: CallScalar) {
        self.call_scalars
            .entry(fn_id)
            .or_default()
            .insert(call, scalar);
    }

    /// Record that the annotated `let` whose value is `value` inside fn
    /// `fn_id` converts it into `scalar`.
    pub fn insert_slot_scalar(&mut self, fn_id: FnId, value: ExprId, scalar: CallScalar) {
        self.slot_scalars
            .entry(fn_id)
            .or_default()
            .insert(value, scalar);
    }

    /// Record that the variant match-arm pattern at `span` inside fn `fn_id`
    /// names variant `variant`.
    pub fn insert_variant_head(&mut self, fn_id: FnId, span: Span, variant: TypeId) {
        self.variant_heads
            .entry(fn_id)
            .or_default()
            .insert(span, variant);
    }

    /// Build the prepared form: EVERY captured body is walked once, resolving
    /// its callees to slots, decoding its literals from source, carrying its
    /// settled variant heads, and measuring its call frame — the whole of the
    /// law *"a resolved body is prepared exactly once, when the provider that
    /// owns it is built."* Call it after the last `insert_*`; the bounded
    /// evaluator reads only what this produced.
    ///
    /// The raw bodies MOVE into their prepared form (nothing is duplicated),
    /// and every other query — [`Self::inline_leaf`], the size-arithmetic fold —
    /// reads straight through it.
    pub fn prepare(&mut self) {
        let bodies = std::mem::take(&mut self.bodies);
        let srcs = std::mem::take(&mut self.srcs);
        let mut slots = SlotTable::default();
        // Every fn that owns an opcode or a body gets its slot up front, so the
        // callee walk below can only ever *re-use* a slot for those. Both sweeps
        // — and the `prepared` walk beneath them, which mints the callees' slots —
        // run in ascending `FnId` (the `BTreeMap` law above), so the whole slot
        // assignment is reproducible process to process.
        for &fn_id in self.opcodes.keys() {
            slots.slot_of(fn_id);
        }
        for &fn_id in bodies.keys() {
            slots.slot_of(fn_id);
        }
        let mut prepared: Vec<(u32, PreparedBody)> = Vec::with_capacity(bodies.len());
        for (fn_id, body) in bodies {
            let slot = slots.slot_of(fn_id);
            let facts = BodyFacts {
                targets: self.method_targets.get(&fn_id),
                scalars: self.call_scalars.get(&fn_id),
                slot_scalars: self.slot_scalars.get(&fn_id),
                heads: self.variant_heads.get(&fn_id),
            };
            let src = srcs.get(&fn_id).map_or("", AsRef::as_ref);
            prepared.push((slot, prepare_body(body, src, facts, &mut slots)));
        }
        let mut entries: Vec<Entry> = (0..slots.len()).map(|_| Entry::default()).collect();
        for (fn_id, opcode) in &self.opcodes {
            if let Some(slot) = slots.get(*fn_id) {
                entries[slot as usize].op = Some(leaf_op(opcode));
            }
        }
        for (slot, body) in prepared {
            entries[slot as usize].body = Some(body);
        }
        self.entries = entries;
        self.slots = slots;
    }

    /// Whether [`Self::prepare`] has run over everything captured — the
    /// contract [`crate::BoundedEvaluator`] asserts on. Preparation MOVES the
    /// raw bodies into their prepared form, so an un-prepared capture is
    /// exactly a non-empty raw-body map.
    pub(crate) fn is_prepared(&self) -> bool {
        self.bodies.is_empty()
    }

    /// The slot a top-level [`crate::BoundedEvaluator::evaluate`] enters `fn_id`
    /// through — the one and only lookup a whole evaluation performs.
    pub(crate) fn slot_of(&self, fn_id: FnId) -> Option<u32> {
        self.slots.get(fn_id)
    }

    /// The prepared entry behind a callee slot.
    pub(crate) fn entry(&self, slot: u32) -> Option<&Entry> {
        self.entries.get(slot as usize)
    }

    /// `fn_id`'s lowered body — from the raw capture before [`Self::prepare`],
    /// and from its prepared form after.
    fn body(&self, fn_id: FnId) -> Option<&Body> {
        if let Some(body) = self.bodies.get(&fn_id) {
            return Some(body);
        }
        let slot = self.slots.get(fn_id)?;
        Some(self.entries.get(slot as usize)?.body.as_ref()?.body())
    }

    fn opcode(&self, fn_id: FnId) -> Option<&str> {
        self.opcodes.get(&fn_id).map(String::as_str)
    }

    /// The floor-leaf [`FnId`] a resolved impl method **inlines to**, or `None`
    /// when its body is not a single leaf application forwarding the method's
    /// own parameters.
    ///
    /// The **direct-to-instruction** shape (`plan_traits.md` §4): a primitive
    /// `impl` whose body is one `Floor.*` leaf over its own parameters
    /// (`Floor::iadd(a, b)`) *is* that leaf — aggressively inlined, still an
    /// `impl`, not a separate dispatch path (`plan_coherence.md` §1a). The Floor
    /// pass keys its inline emission off this **shape** query: a single `Call`
    /// whose callee carries a floor opcode (leaf identity by opcode presence,
    /// never a name/glyph/type/opcode-string match — the same content-free
    /// discipline as [`interpret_fn`]) and whose `arity` arguments are exactly the
    /// parameters `Local(0..arity)` in declaration order. Any other body — a
    /// via-trait impl (its callee is no leaf), a reordered or wrapped forward, a
    /// wrong arity — yields `None`, keeping its ordinary monomorphized `Call`.
    ///
    /// Inlining is order-preserving by construction: the emitted `Call(leaf,
    /// call_args)` hands the leaf exactly the operands the `impl` body would have
    /// forwarded, in the same positions — so the leaf's own operand semantics
    /// (which way `isub` subtracts) are untouched.
    #[must_use]
    pub fn inline_leaf(&self, fn_id: FnId, arity: usize) -> Option<FnId> {
        let body = self.body(fn_id)?;
        let root = unwrap_tail(body, body.root());
        let ExprKind::Call { callee, args } = &body.expr(root).kind else {
            return None;
        };
        if args.len() != arity {
            return None;
        }
        let leaf = fn_of(body, *callee).ok()?;
        // Leaf identity is opcode presence: this callee is a `= intrinsic.<op>`
        // floor leaf. Never a name/opcode-string probe.
        self.opcode(leaf)?;
        // Each argument forwards the parameter at its own position, in order.
        let forwards = args.iter().enumerate().all(|(k, &a)| {
            matches!(
                &body.expr(a).kind,
                ExprKind::Ref(Resolution::Local(LocalId(i))) if *i as usize == k
            )
        });
        forwards.then_some(leaf)
    }
}

/// Peel an empty-statement trailing-expression `Block { tail }` wrapper to reach
/// a body's value expression — a `= expr` body may lower as a bare expression or
/// as a block whose only content is that tail. Mirrors [`interpret_expr`]'s block
/// arm; the recursion is bounded by the (tiny, well-founded) block nesting.
fn unwrap_tail(body: &Body, id: ck_hir::ExprId) -> ck_hir::ExprId {
    match &body.expr(id).kind {
        ExprKind::Block {
            stmts,
            tail: Some(tail),
        } if stmts.is_empty() => unwrap_tail(body, *tail),
        _ => id,
    }
}

/// The read-only context the const-eval engine folds against — the same
/// project-global tables the method-call resolver already holds, plus the body
/// provider.
pub(crate) struct ConstEvalCtx<'a> {
    pub coherence: &'a ProjectCoherenceTable,
    pub trait_methods: &'a TraitMethodTable,
    pub interner: &'a Interner,
    pub bodies: &'a ConstEvalBodies,
}

/// A const-fold failure — a non-constant parameter, an unresolvable fold step
/// (outside the closed foldable set), or a computed size `Size` does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConstEvalErr {
    /// A parameter reference with no binding in the capture env.
    NonConst(Symbol),
    /// The fold reached a shape outside the closed foldable set (a body the
    /// engine cannot interpret, an unresolved method, a missing body).
    Unresolvable,
    /// A step of the size arithmetic has no answer at the size's scalar
    /// (**E0748**): `40000 + 40000` at `Size`, or `0 - 1`.
    Overflow,
}

/// Rebuild `ty`, const-evaluating every symbolic value argument
/// ([`ConstValue::Sym`]) to its concrete [`ConstValue::Int`], using the capture
/// `env` (`sa → 4`, `sb → 2`). A non-symbolic type is returned unchanged (the
/// concrete-impl path — `Convert`'s `Fahrenheit` output pays nothing). The
/// arithmetic type of each value slot is its own declared type (`Size` → `u16`),
/// so the fold routes through that scalar's operator impls.
pub(crate) fn subst_and_eval_ty(
    ty: &Ty,
    env: &[(Symbol, u64)],
    cx: &ConstEvalCtx<'_>,
) -> Result<Ty, ConstEvalErr> {
    match ty {
        Ty::Value {
            name,
            ty: decl_ty,
            value: ConstValue::Sym(expr),
        } => {
            let arith_id = scalar_id(decl_ty);
            let v = eval(expr, env, arith_id, cx)?;
            Ok(Ty::Value {
                name: *name,
                ty: decl_ty.clone(),
                value: ConstValue::Int(v),
            })
        }
        Ty::Nominal { id, args } => {
            let new_args: Result<Vec<Ty>, _> =
                args.iter().map(|a| subst_and_eval_ty(a, env, cx)).collect();
            Ok(Ty::nominal(*id, new_args?))
        }
        // Every other shape carries no symbolic value slot — returned verbatim.
        other => Ok(other.clone()),
    }
}

/// The [`TypeId`] of a value parameter's declared scalar type (`Size` → the
/// `u16` leaf), or `None` for a non-nominal declared type (unreachable for a
/// value parameter, which always declares a scalar).
fn scalar_id(decl_ty: &Ty) -> Option<TypeId> {
    match decl_ty {
        Ty::Nominal { id, .. } => Some(*id),
        _ => None,
    }
}

/// Evaluate one symbolic value expression to a concrete `u64` over the capture
/// `env`. `arith_id` is the scalar type the arithmetic ranges over (`u16` for a
/// `Size`), used to select the operator impl by its operand pair and to run
/// every step of it at that scalar's repr.
fn eval(
    expr: &ConstExpr,
    env: &[(Symbol, u64)],
    arith_id: Option<TypeId>,
    cx: &ConstEvalCtx<'_>,
) -> Result<u64, ConstEvalErr> {
    match expr {
        ConstExpr::Lit(n) => Ok(*n),
        ConstExpr::Param(sym) => env
            .iter()
            .find(|(s, _)| s == sym)
            .map(|(_, v)| *v)
            .ok_or(ConstEvalErr::NonConst(*sym)),
        ConstExpr::Call { method, args } => {
            let vals: Vec<u64> = args
                .iter()
                .map(|a| eval(a, env, arith_id, cx))
                .collect::<Result<_, _>>()?;
            let arith_id = arith_id.ok_or(ConstEvalErr::Unresolvable)?;
            let repr = cx
                .interner
                .leaf_repr(arith_id)
                .ok_or(ConstEvalErr::Unresolvable)?;
            let fn_id = resolve_method_impl(*method, arith_id, vals.len(), cx)?;
            interpret_fn(fn_id, &vals, repr, cx, 0)
        }
    }
}

/// Resolve a method [`Symbol`] over operands of type `arith_id` (all the same
/// scalar, for size arithmetic) to the concrete impl-method [`FnId`], through
/// coherence: the trait declaring `method` at this arity whose impl covers the
/// operand pair. No trait name is matched — the candidate trait is the unique
/// one `traits_for(arith_id)` declares the method on.
fn resolve_method_impl(
    method: Symbol,
    arith_id: TypeId,
    arity: usize,
    cx: &ConstEvalCtx<'_>,
) -> Result<FnId, ConstEvalErr> {
    let trait_id = cx
        .coherence
        .traits_for(arith_id)
        .into_iter()
        .find(|&t| cx.trait_methods.lookup(t, method, arity).is_some())
        .ok_or(ConstEvalErr::Unresolvable)?;
    // Size-arithmetic operands are scalar leaves (`u16`) with no value arguments —
    // head-only slots.
    let inputs: Vec<SlotKey> = std::iter::repeat_n(arith_id, arity)
        .map(SlotKey::head_only)
        .collect();
    let impl_id = cx
        .coherence
        .impl_for_inputs(trait_id, &inputs)
        .ok_or(ConstEvalErr::Unresolvable)?;
    cx.interner
        .impl_method(impl_id, method)
        .ok_or(ConstEvalErr::Unresolvable)
}

/// Interpret a resolved fn over concrete argument values, every integer step at
/// `repr`. An intrinsic fn folds by its opcode; any other fn interprets its
/// lowered body (a `Floor::iadd(a, b)` call chain), its parameters bound
/// positionally to `args`.
fn interpret_fn(
    fn_id: FnId,
    args: &[u64],
    repr: LeafRepr,
    cx: &ConstEvalCtx<'_>,
    depth: u32,
) -> Result<u64, ConstEvalErr> {
    if depth > MAX_FOLD_DEPTH {
        return Err(ConstEvalErr::Unresolvable);
    }
    if let Some(opcode) = cx.bodies.opcode(fn_id) {
        return fold_opcode(opcode, args, repr);
    }
    let body = cx.bodies.body(fn_id).ok_or(ConstEvalErr::Unresolvable)?;
    interpret_expr(body, body.root(), args, repr, cx, depth + 1)
}

/// Interpret one expression of a lowered body over the fn's parameter values.
/// The closed foldable set: a parameter reference (substitute), a `Call` to
/// another fn (recurse), or a trailing-expression block. Anything else is
/// [`ConstEvalErr::Unresolvable`] — the engine folds only the arithmetic spine.
fn interpret_expr(
    body: &Body,
    id: ck_hir::ExprId,
    params: &[u64],
    repr: LeafRepr,
    cx: &ConstEvalCtx<'_>,
    depth: u32,
) -> Result<u64, ConstEvalErr> {
    if depth > MAX_FOLD_DEPTH {
        return Err(ConstEvalErr::Unresolvable);
    }
    match &body.expr(id).kind {
        ExprKind::Ref(Resolution::Local(LocalId(i))) => params
            .get(*i as usize)
            .copied()
            .ok_or(ConstEvalErr::Unresolvable),
        ExprKind::Call { callee, args } => {
            let callee_fn = fn_of(body, *callee)?;
            let arg_vals: Vec<u64> = args
                .iter()
                .map(|a| interpret_expr(body, *a, params, repr, cx, depth + 1))
                .collect::<Result<_, _>>()?;
            interpret_fn(callee_fn, &arg_vals, repr, cx, depth + 1)
        }
        ExprKind::Block {
            stmts,
            tail: Some(tail),
        } if stmts.is_empty() => interpret_expr(body, *tail, params, repr, cx, depth + 1),
        _ => Err(ConstEvalErr::Unresolvable),
    }
}

/// The callee [`FnId`] of a call — the resolved item behind a `Ref`. `None`
/// (surfaced as [`ConstEvalErr::Unresolvable`]) for an indirect / unresolved
/// callee, outside the foldable set.
fn fn_of(body: &Body, callee: ck_hir::ExprId) -> Result<FnId, ConstEvalErr> {
    match &body.expr(callee).kind {
        ExprKind::Ref(Resolution::Item(ItemRef::Fn(fn_id))) => Ok(*fn_id),
        _ => Err(ConstEvalErr::Unresolvable),
    }
}

/// A floor leaf's step of the size arithmetic, through the one exact integer
/// fold ([`ck_hir::fold_int`]) at the size scalar's `repr`: a size is the
/// number the program's own `Size` arithmetic computes, so a step past the
/// scalar's maximum or below zero is [`ConstEvalErr::Overflow`] (E0748), never
/// a wrap or a clamp. A leaf outside the integer set, or a division by zero,
/// is [`ConstEvalErr::Unresolvable`] (fail-soft, no fabricated value).
fn fold_opcode(opcode: &str, args: &[u64], repr: LeafRepr) -> Result<u64, ConstEvalErr> {
    let (op, arity) = IntOp::of_opcode(opcode).ok_or(ConstEvalErr::Unresolvable)?;
    // An operand the scalar does not hold is a size no step of this arithmetic
    // could have produced.
    let held = |v: &u64| {
        repr.hold(i128::from(*v))
            .map_err(|_| ConstEvalErr::Overflow)
    };
    let answer = match (arity, args) {
        (Arity::Binary, [a, b]) => fold_int(op, repr, held(a)?, held(b)?),
        (Arity::Negation, [a]) => fold_neg(repr, held(a)?),
        _ => return Err(ConstEvalErr::Unresolvable),
    };
    match answer {
        // A size is never negative: a signed size scalar's negative step is
        // outside every size.
        Ok(word) => u64::try_from(repr.read(word)).map_err(|_| ConstEvalErr::Overflow),
        Err(IntRefusal::DivideByZero) => Err(ConstEvalErr::Unresolvable),
        Err(IntRefusal::Overflow | IntRefusal::ShiftPastWidth) => Err(ConstEvalErr::Overflow),
    }
}

#[cfg(test)]
mod slot_minting_tests {
    //! The **reproducible-emit gate** for [`ConstEvalBodies::prepare`]'s slot
    //! minting (owner mandate, 2026-08-10: "the binaries need to be byte
    //! comparable"). `prepare` sweeps its captures' keys to hand out slot ids; if
    //! those captures are `HashMap`s the sweep runs in `RandomState` order and the
    //! ids are minted by hash order (probed on the real compiler: the same
    //! `ckc check` minted a differently-permuted 629-slot table on every run).
    //!
    //! Nothing iterates the resulting `entries` today — it is only ever indexed by
    //! slot — so no emitted byte moved. This gate is the *lock*: it pins the
    //! assignment to ascending [`FnId`] (a dense allocation index minted
    //! sequentially by `Interner::alloc_fn` in source order — the deterministic
    //! origin) so a future pass that DOES iterate cannot quietly inherit a leak.

    use ck_hir::{BodyBuilder, ExprKind as HirExprKind, FnId, ItemRef, Resolution};
    use ck_span::{BytePos, FileId, Span};

    use super::ConstEvalBodies;

    /// How many leaves (and, separately, how many bodies) the fixture captures.
    const WIDTH: u32 = 12;
    /// Fresh providers built in this one process. Each allocates fresh maps, and
    /// `RandomState::new` bumps a thread-local key per construction — so these
    /// stand in for many processes. ONE provider has one seed and would prove
    /// nothing (the fake-gate trap `reproducible_emit.rs` documents).
    const REBUILDS: usize = 64;

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(1))
    }

    /// Leaf `FnId(100 + i)` for each `i`, and body `FnId(200 + i)` whose whole
    /// body is `leaf_i()`. Every fn is mentioned exactly once per sweep, so the
    /// slot assignment is fully determined by the two key sweeps' order.
    fn provider() -> ConstEvalBodies {
        let mut provider = ConstEvalBodies::new();
        for i in 0..WIDTH {
            let leaf = FnId(100 + i);
            provider.insert_opcode(leaf, "iadd".to_owned());

            let mut b = BodyBuilder::new();
            let callee = b.alloc(
                HirExprKind::Ref(Resolution::Item(ItemRef::Fn(leaf))),
                span(),
            );
            let call = b.alloc(
                HirExprKind::Call {
                    callee,
                    args: Vec::new(),
                },
                span(),
            );
            let body = b.finish(call);
            provider.insert_body(FnId(200 + i), body);
        }
        provider
    }

    #[test]
    fn slots_are_minted_in_ascending_fn_id_under_every_hasher_seed() {
        // The opcode sweep runs first and claims `0..WIDTH` for the leaves in
        // ascending `FnId`; the body sweep then claims `WIDTH..2*WIDTH`.
        let expected: Vec<(FnId, u32)> = (0..WIDTH)
            .map(|i| (FnId(100 + i), i))
            .chain((0..WIDTH).map(|i| (FnId(200 + i), WIDTH + i)))
            .collect();

        for rebuild in 0..REBUILDS {
            let mut provider = provider();
            provider.prepare();
            let got: Vec<(FnId, u32)> = expected
                .iter()
                .map(|&(fn_id, _)| (fn_id, provider.slot_of(fn_id).expect("every fn got a slot")))
                .collect();
            assert_eq!(
                got, expected,
                "rebuild {rebuild}: `prepare` minted slot ids in a hasher-dependent order — the \
                 captures must be `BTreeMap`s so the sweep runs in ascending `FnId`, the one \
                 origin that is stable process to process"
            );
        }
    }
}

#[cfg(test)]
mod inline_leaf_tests {
    //! The **shape gate** for the direct-to-instruction inline law
    //! ([`ConstEvalBodies::inline_leaf`]): a one-leaf impl body forwarding its
    //! parameters classifies to the leaf; a reordered forward, a non-leaf callee,
    //! or a wrong arity does not — the pass then keeps its ordinary `Call`.

    use ck_hir::{BodyBuilder, ExprKind as HirExprKind, FnId, ItemRef, LocalId, Resolution};
    use ck_span::{BytePos, FileId, Span};

    use super::ConstEvalBodies;

    const IMPL_FN: FnId = FnId(40);
    const LEAF_FN: FnId = FnId(41);

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(1))
    }

    /// A [`ConstEvalBodies`] whose leaf `LEAF_FN` carries an opcode, and whose
    /// `IMPL_FN` body is `LEAF_FN(refs…)` — the `refs` given as `LocalId`s.
    fn bodies_with(arg_locals: &[u32]) -> ConstEvalBodies {
        let mut b = BodyBuilder::new();
        let callee = b.alloc(
            HirExprKind::Ref(Resolution::Item(ItemRef::Fn(LEAF_FN))),
            span(),
        );
        let args = arg_locals
            .iter()
            .map(|&i| b.alloc(HirExprKind::Ref(Resolution::Local(LocalId(i))), span()))
            .collect();
        let call = b.alloc(HirExprKind::Call { callee, args }, span());
        let body = b.finish(call);

        let mut provider = ConstEvalBodies::new();
        provider.insert_opcode(LEAF_FN, "iadd".to_owned());
        provider.insert_body(IMPL_FN, body);
        provider
    }

    #[test]
    fn a_forwarding_one_leaf_body_classifies_to_the_leaf() {
        let provider = bodies_with(&[0, 1]);
        assert_eq!(provider.inline_leaf(IMPL_FN, 2), Some(LEAF_FN));
    }

    #[test]
    fn a_reordered_forward_does_not_inline() {
        // `LEAF(b, a)` — the operands are not `Local(0), Local(1)` in order, so
        // inlining `Call(leaf, call_args)` would reorder them: refused.
        let provider = bodies_with(&[1, 0]);
        assert_eq!(provider.inline_leaf(IMPL_FN, 2), None);
    }

    #[test]
    fn a_wrong_arity_does_not_inline() {
        // The body forwards two params, but the call passes three operands.
        let provider = bodies_with(&[0, 1]);
        assert_eq!(provider.inline_leaf(IMPL_FN, 3), None);
    }

    #[test]
    fn a_non_leaf_callee_does_not_inline() {
        // The callee carries no opcode (it is a via-trait impl, not a floor leaf).
        let mut b = BodyBuilder::new();
        let callee = b.alloc(
            HirExprKind::Ref(Resolution::Item(ItemRef::Fn(FnId(99)))),
            span(),
        );
        let arg = b.alloc(HirExprKind::Ref(Resolution::Local(LocalId(0))), span());
        let call = b.alloc(
            HirExprKind::Call {
                callee,
                args: vec![arg],
            },
            span(),
        );
        let body = b.finish(call);
        let mut provider = ConstEvalBodies::new();
        provider.insert_body(IMPL_FN, body);
        assert_eq!(provider.inline_leaf(IMPL_FN, 1), None);
    }
}
