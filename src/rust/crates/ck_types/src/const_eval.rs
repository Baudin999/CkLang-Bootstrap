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

use std::collections::HashMap;

use ck_hir::{Body, ExprKind, FnId, Interner, ItemRef, LocalId, Resolution, Symbol, TypeId};

use crate::Ty;
use crate::coherence::ProjectCoherenceTable;
use crate::coherence_key::SlotKey;
use crate::const_value::{ConstExpr, ConstValue};
use crate::trait_methods::TraitMethodTable;

/// The maximum body-interpreter recursion depth — the bounded-everything cap
/// over the fold chain (`add` impl body → `Floor::iadd` leaf is depth 2). Over
/// it → [`ConstEvalErr::Unresolvable`].
const MAX_FOLD_DEPTH: u32 = 32;

/// The upper bound of a `Size` value (`u16::MAX`) — a computed size above it is
/// the overflow error (**E0748**, constraint B).
pub(crate) const SIZE_MAX: u64 = u16::MAX as u64;

/// The lowered bodies + floor opcodes the const-eval engine folds through,
/// gathered project-globally (across every page) so a cross-page impl / floor
/// body is reachable during checking. Built by the check harness and threaded
/// into the walker; owned data (no borrow into the pages), so it threads as a
/// single reference with no lifetime churn.
#[derive(Debug, Default)]
pub struct ConstEvalBodies {
    /// Each reachable fn's lowered HIR body (the `add` impl's `Floor::iadd(a,
    /// b)`), interpreted on demand.
    bodies: HashMap<FnId, Body>,
    /// Each floor-intrinsic fn's opcode (`Floor::iadd` → `"iadd"`), read from
    /// its `= intrinsic.<opcode>` body — the leaf the fold bottoms at.
    opcodes: HashMap<FnId, String>,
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

    fn body(&self, fn_id: FnId) -> Option<&Body> {
        self.bodies.get(&fn_id)
    }

    fn opcode(&self, fn_id: FnId) -> Option<&str> {
        self.opcodes.get(&fn_id).map(String::as_str)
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
/// (outside the closed foldable set), or a computed size over [`SIZE_MAX`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConstEvalErr {
    /// A parameter reference with no binding in the capture env.
    NonConst(Symbol),
    /// The fold reached a shape outside the closed foldable set (a body the
    /// engine cannot interpret, an unresolved method, a missing body).
    Unresolvable,
    /// The computed value exceeded [`SIZE_MAX`] (**E0748**). Carries the value.
    Overflow(u64),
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
            if v > SIZE_MAX {
                return Err(ConstEvalErr::Overflow(v));
            }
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
/// `Size`), used to select the operator impl by its operand pair.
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
            let fn_id = resolve_method_impl(*method, arith_id, vals.len(), cx)?;
            interpret_fn(fn_id, &vals, cx, 0)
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

/// Interpret a resolved fn over concrete argument values. An intrinsic fn folds
/// by its opcode; any other fn interprets its lowered body (a `Floor::iadd(a,
/// b)` call chain), its parameters bound positionally to `args`.
fn interpret_fn(
    fn_id: FnId,
    args: &[u64],
    cx: &ConstEvalCtx<'_>,
    depth: u32,
) -> Result<u64, ConstEvalErr> {
    if depth > MAX_FOLD_DEPTH {
        return Err(ConstEvalErr::Unresolvable);
    }
    if let Some(opcode) = cx.bodies.opcode(fn_id) {
        return fold_opcode(opcode, args);
    }
    let body = cx.bodies.body(fn_id).ok_or(ConstEvalErr::Unresolvable)?;
    interpret_expr(body, body.root(), args, cx, depth + 1)
}

/// Interpret one expression of a lowered body over the fn's parameter values.
/// The closed foldable set: a parameter reference (substitute), a `Call` to
/// another fn (recurse), or a trailing-expression block. Anything else is
/// [`ConstEvalErr::Unresolvable`] — the engine folds only the arithmetic spine.
fn interpret_expr(
    body: &Body,
    id: ck_hir::ExprId,
    params: &[u64],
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
                .map(|a| interpret_expr(body, *a, params, cx, depth + 1))
                .collect::<Result<_, _>>()?;
            interpret_fn(callee_fn, &arg_vals, cx, depth + 1)
        }
        ExprKind::Block {
            stmts,
            tail: Some(tail),
        } if stmts.is_empty() => interpret_expr(body, *tail, params, cx, depth + 1),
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

/// The one sanctioned per-opcode fold table — the same 1:1 opcode map codegen
/// emits (`ck_lower`'s `ScalarBinOp`), keyed by the floor opcode string. Wide
/// `u64` arithmetic (no `u16` wrap), so a sum over `Size::MAX` surfaces as the
/// overflow the caller gates on (E0748), never a silent wrap. Only the scalar
/// arithmetic opcodes size expressions reach are folded; any other opcode is
/// [`ConstEvalErr::Unresolvable`] (fail-soft, no fabricated value).
fn fold_opcode(opcode: &str, args: &[u64]) -> Result<u64, ConstEvalErr> {
    let [a, b] = args else {
        return Err(ConstEvalErr::Unresolvable);
    };
    let (a, b) = (*a, *b);
    match opcode {
        "iadd" => Ok(a.wrapping_add(b)),
        "isub" => Ok(a.saturating_sub(b)),
        "imul" => Ok(a.wrapping_mul(b)),
        "udiv" | "sdiv" if b != 0 => Ok(a / b),
        "urem" | "srem" if b != 0 => Ok(a % b),
        _ => Err(ConstEvalErr::Unresolvable),
    }
}
