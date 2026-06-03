//! Flow narrowing — `TY7`'s `Assert::guard` recognizer (the narrowing sliver).
//!
//! A *successful* `Assert::guard(p)` guarantees its predicate `p` held, so the
//! continuation (the statements after it in the same block, plus the block's
//! tail) may read narrowed types for the locals `p` constrains. This module is
//! the finite recognizer from
//! `docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`: given the
//! HIR of a guard predicate it returns a `LocalId → Ty` delta, and **silently
//! returns the empty delta for any shape it does not recognize** — a predicate
//! the recognizer cannot prove simply does not narrow (the same "no
//! Hindley-Milner" discipline TY3 applies to inference).
//!
//! Recognized shapes (locked 2026-06-03; the value-position operators they
//! ride on are the TY7 front-end slice):
//!
//! - `x is T`            → `x` to `T`
//! - `x is not T`        → `x` to the residual (its current type minus `T`)
//! - `not (x is T)`      → same as `x is not T` (and `not` flips a nested test)
//! - `p and q`           → both deltas apply (conjunction)
//! - `x is T or x is U`  → `x` to `T or U` (same local on both sides)
//! - `s == EmptyString`  → `s` to `EmptyString` (the value-level `String` split)
//! - `s != EmptyString`  → `s` to the residual (its current type minus
//!   `EmptyString`, i.e. `String` for a `String or EmptyString` local)
//!
//! The `== / != EmptyString` rows are the **value-algebra** mirror of the
//! `is / is not` type-algebra rows: an operand whose synthesized type is
//! [`Ty::EmptyString`] (the `""` literal) on one side and a bare local on the
//! other narrows exactly as the corresponding `is` / `is not` would. The two
//! algebras never mix in one expression ([`docs/syntax.md`]), so this row is
//! recognized only when no outstanding `not` is in flight.
//!
//! Deferred (no narrowing yet, no false diagnostic): De Morgan under `not`
//! (`not (p and q)`) and `Assert::guard` continuation across non-block
//! boundaries.
//!
//! The asserted type is read off the CST `TypeTestExpr` node at the test's
//! span (the manifest-read discipline the turbofish and `let`-annotation
//! readers use); the HIR `TypeTest` node carries only the value and negation.

use ck_hir::{BinOp, ExprId, ExprKind, LocalId, Resolution, UnOp};
use ck_syntax::{SyntaxKind, TypeTestExpr};

use crate::Ty;
use crate::check::Walker;
use crate::lift::lift_required_type_ref;
use crate::value_turbofish::find_node_with_span;

/// If `stmt_expr` is an `Assert::guard(pred)` call, return its single predicate
/// argument; `None` for any other expression. `Assert` is the ambient built-in
/// effect (users cannot redeclare it — it collides), so recognizing it by
/// effect-name + op-name off the interner is sound and needs no extra handle
/// threaded into the walker.
pub(crate) fn assert_guard_arg(cx: &Walker<'_>, stmt_expr: ExprId) -> Option<ExprId> {
    let ExprKind::Call { callee, args } = &cx.body.expr(stmt_expr).kind else {
        return None;
    };
    if args.len() != 1 {
        return None;
    }
    let ExprKind::Ref(Resolution::Op(op_id)) = cx.body.expr(*callee).kind else {
        return None;
    };
    let op = cx.interner.op_data(op_id);
    let effect = cx.interner.effect_data(op.effect);
    (cx.interner.resolve(effect.name) == "Assert" && cx.interner.resolve(op.name) == "guard")
        .then(|| args[0])
}

/// The `LocalId → Ty` delta a recognized guard predicate `pred` implies for its
/// continuation. Empty when the predicate is a shape the recognizer does not
/// understand.
pub(crate) fn guard_narrowing(cx: &mut Walker<'_>, pred: ExprId) -> Vec<(LocalId, Ty)> {
    recognize(cx, pred, false)
}

/// Walk a boolean predicate, accumulating narrowings. `flip` carries an
/// outstanding logical negation (one `not`): a flipped type test narrows to the
/// residual instead of the type. `flip` deliberately does **not** distribute
/// through `and` / `or` (De Morgan) — a flipped conjunction/disjunction is not
/// recognized and yields the empty delta.
fn recognize(cx: &mut Walker<'_>, pred: ExprId, flip: bool) -> Vec<(LocalId, Ty)> {
    // Match ergonomics bind the (Copy) operand handles as references behind
    // `&self.body`; deref them before the recursive calls take `&mut cx`.
    match &cx.body.expr(pred).kind {
        ExprKind::TypeTest { value, negated } => type_test_delta(cx, pred, *value, *negated ^ flip),
        ExprKind::UnaryOp {
            op: UnOp::Not,
            operand,
        } => recognize(cx, *operand, !flip),
        ExprKind::BinaryOp {
            op: BinOp::And,
            lhs,
            rhs,
        } if !flip => {
            let (lhs, rhs) = (*lhs, *rhs);
            let mut delta = recognize(cx, lhs, false);
            delta.extend(recognize(cx, rhs, false));
            delta
        }
        ExprKind::BinaryOp {
            op: BinOp::Or,
            lhs,
            rhs,
        } if !flip => {
            let (lhs, rhs) = (*lhs, *rhs);
            let lhs = recognize(cx, lhs, false);
            let rhs = recognize(cx, rhs, false);
            merge_disjunction(&lhs, &rhs)
        }
        // The value-algebra `String` split. `==` is the positive case (narrow
        // to `EmptyString`), `!=` the negative (narrow to the residual) — the
        // exact mirror of `is` / `is not`. Recognized only with no outstanding
        // `not`, since the value- and type-algebras never mix in one expression.
        ExprKind::BinaryOp {
            op: BinOp::Eq,
            lhs,
            rhs,
        } if !flip => string_split_delta(cx, *lhs, *rhs, false),
        ExprKind::BinaryOp {
            op: BinOp::Ne,
            lhs,
            rhs,
        } if !flip => string_split_delta(cx, *lhs, *rhs, true),
        _ => Vec::new(),
    }
}

/// The delta for a single `value is [not] T`. Narrows only when `value` is a
/// direct local reference and the asserted type lifts; `negated` narrows to the
/// residual of the local's current type minus `T`.
fn type_test_delta(
    cx: &mut Walker<'_>,
    test: ExprId,
    value: ExprId,
    negated: bool,
) -> Vec<(LocalId, Ty)> {
    let Some(local) = local_ref(cx, value) else {
        return Vec::new();
    };
    let Some(asserted) = lift_test_type(cx, test) else {
        return Vec::new();
    };
    vec![(local, narrow_to(cx, local, asserted, negated))]
}

/// The delta for an `s == EmptyString` / `s != EmptyString` test. Narrows when
/// one operand is a bare local reference and the **other** operand's
/// synthesized type is exactly [`Ty::EmptyString`] (the `""` literal). `==`
/// narrows the local to `EmptyString` (positive); `!=` to the residual of its
/// current type minus `EmptyString` (negative) — the value-algebra mirror of
/// `is` / `is not`. Any other shape yields the empty delta.
fn string_split_delta(
    cx: &Walker<'_>,
    lhs: ExprId,
    rhs: ExprId,
    negated: bool,
) -> Vec<(LocalId, Ty)> {
    let local = if synthed_empty_string(cx, rhs) {
        local_ref(cx, lhs)
    } else if synthed_empty_string(cx, lhs) {
        local_ref(cx, rhs)
    } else {
        None
    };
    let Some(local) = local else {
        return Vec::new();
    };
    vec![(local, narrow_to(cx, local, Ty::EmptyString, negated))]
}

/// Narrow `local` to `asserted` (positive) or to the residual of its current
/// type minus `asserted` (negated) — the shared core of the `is` / `is not`
/// and `== / != EmptyString` rows.
fn narrow_to(cx: &Walker<'_>, local: LocalId, asserted: Ty, negated: bool) -> Ty {
    if negated {
        let current = cx
            .results
            .locals
            .get(&local)
            .cloned()
            .unwrap_or(Ty::Unknown);
        residual(&current, &asserted)
    } else {
        asserted
    }
}

/// Whether the expression `id` synthesized to the `EmptyString` split member.
/// The body walk types every operand before the block-level recognizer runs
/// (`docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`), so the
/// side-table entry is present; a missing entry (totality bug) reads as `false`.
fn synthed_empty_string(cx: &Walker<'_>, id: ExprId) -> bool {
    matches!(cx.results.types.get(&id), Some(Ty::EmptyString))
}

/// Merge the two sides of a recognized disjunction (`p or q`). Sound only when
/// both sides narrow the **same** single local — then the result is the union
/// (`x is T or x is U` ⇒ `x: T or U`). Any other shape (different locals, more
/// than one binding per side) cannot be soundly narrowed by a disjunction, so
/// it yields the empty delta.
fn merge_disjunction(lhs: &[(LocalId, Ty)], rhs: &[(LocalId, Ty)]) -> Vec<(LocalId, Ty)> {
    match (lhs, rhs) {
        ([(l, lt)], [(r, rt)]) if l == r => {
            vec![(*l, Ty::union([lt.clone(), rt.clone()]))]
        }
        _ => Vec::new(),
    }
}

/// The local a value expression directly references, or `None` if it is not a
/// bare local reference (a field access, call, etc. does not narrow).
fn local_ref(cx: &Walker<'_>, value: ExprId) -> Option<LocalId> {
    match cx.body.expr(value).kind {
        ExprKind::Ref(Resolution::Local(id)) => Some(id),
        _ => None,
    }
}

/// Lift the asserted type of the `TypeTestExpr` at `test`'s span off the CST,
/// reading it exactly as a `let` annotation or type-assert pattern does.
fn lift_test_type(cx: &mut Walker<'_>, test: ExprId) -> Option<Ty> {
    let root = cx.body_cst?;
    let span = cx.body.expr(test).span;
    let node = find_node_with_span(root, span, SyntaxKind::TypeTestExpr)?;
    let tref = TypeTestExpr::from_node(node)?.ty()?;
    Some(lift_required_type_ref(
        tref,
        cx.src,
        cx.scope,
        cx.interner,
        cx.caller_generics,
    ))
}

/// `current` with every leaf of `removed` dropped — the residual a negative
/// type test narrows to. Leaves are a union's members (or the type itself);
/// the kept leaves are re-unioned, collapsing to `Nothing` when nothing
/// remains (`x: Int`, `x is not Int` ⇒ `Nothing`, which `assignable` then
/// absorbs — a downstream statement after such a guard is dead code, flagged
/// **E0720** by the dead-code sweep in [`crate::check::Walker::synth_block`]).
fn residual(current: &Ty, removed: &Ty) -> Ty {
    let removed_leaves = leaves(removed);
    let kept = leaves(current)
        .into_iter()
        .filter(|l| !removed_leaves.contains(l));
    Ty::union(kept)
}

/// A type's union members, or the type itself for a non-union.
fn leaves(ty: &Ty) -> Vec<Ty> {
    match ty {
        Ty::Union(members) => members.clone(),
        other => vec![other.clone()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::TypeId;

    fn cat() -> Ty {
        Ty::nominal(TypeId(1), vec![])
    }
    fn dog() -> Ty {
        Ty::nominal(TypeId(2), vec![])
    }
    fn bird() -> Ty {
        Ty::nominal(TypeId(3), vec![])
    }

    #[test]
    fn leaves_splits_a_union_and_wraps_a_single() {
        assert_eq!(leaves(&Ty::union([cat(), dog()])), vec![cat(), dog()]);
        assert_eq!(leaves(&cat()), vec![cat()]);
    }

    #[test]
    fn residual_drops_the_removed_member() {
        // `x: Cat or Dog`, `x is not Dog`  ⇒  Cat
        assert_eq!(residual(&Ty::union([cat(), dog()]), &dog()), cat());
        // three-way: `x is not Cat`  ⇒  Dog or Bird
        assert_eq!(
            residual(&Ty::union([cat(), dog(), bird()]), &cat()),
            Ty::union([dog(), bird()]),
        );
    }

    #[test]
    fn residual_of_the_whole_type_is_nothing() {
        // `x: Cat`, `x is not Cat`  ⇒  Nothing (the continuation is dead).
        assert_eq!(residual(&cat(), &cat()), Ty::Nothing);
    }

    #[test]
    fn residual_removing_a_union_drops_each_leaf() {
        // `x is not (Cat or Dog)` removes both leaves.
        assert_eq!(
            residual(
                &Ty::union([cat(), dog(), bird()]),
                &Ty::union([cat(), dog()])
            ),
            bird(),
        );
    }

    #[test]
    fn disjunction_of_one_local_unions_the_two_types() {
        // `x is Cat or x is Dog`  ⇒  x: Cat or Dog
        let x = LocalId(0);
        let merged = merge_disjunction(&[(x, cat())], &[(x, dog())]);
        assert_eq!(merged, vec![(x, Ty::union([cat(), dog()]))]);
    }

    #[test]
    fn disjunction_over_different_locals_does_not_narrow() {
        // `x is Cat or y is Dog` is ambiguous — neither is guaranteed.
        let (x, y) = (LocalId(0), LocalId(1));
        assert!(merge_disjunction(&[(x, cat())], &[(y, dog())]).is_empty());
    }

    #[test]
    fn disjunction_with_an_unrecognized_side_does_not_narrow() {
        let x = LocalId(0);
        assert!(merge_disjunction(&[(x, cat())], &[]).is_empty());
        assert!(merge_disjunction(&[], &[(x, dog())]).is_empty());
    }
}
