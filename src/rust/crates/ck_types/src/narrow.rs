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
//! - `p and q`           → both deltas apply; a local constrained by **both**
//!   sides narrows to their **intersection** (`x is (A or B) and x is (B or C)`
//!   ⇒ `x: B`; disjoint sides ⇒ `Nothing`, an unsatisfiable guard)
//! - `not (p and q)`     → De Morgan: `(not p) or (not q)` (a disjunction)
//! - `not (p or q)`      → De Morgan: `(not p) and (not q)` — the useful case,
//!   `not (x is Cat or x is Dog)` over `Cat or Dog or Bird` ⇒ `x: Bird`
//! - `x is T or x is U`  → `x` to `T or U` (same local on both sides)
//! - `s == EmptyString`  → `s` to `EmptyString` (the value-level `String` split)
//! - `s != EmptyString`  → `s` to the residual (its current type minus
//!   `EmptyString`, i.e. `String` for a `String or EmptyString` local)
//!
//! The `== / != EmptyString` rows are the **value-algebra** mirror of the
//! `is / is not` type-algebra rows: an operand whose synthesized type is
//! the `EmptyString` nominal (the well-known id, the `""` literal) on one side and a bare local on the
//! other narrows exactly as the corresponding `is` / `is not` would. The two
//! algebras never mix in one expression ([`docs/syntax.md`]), so this row is
//! recognized only when no outstanding `not` is in flight.
//!
//! Deferred (no narrowing yet, no false diagnostic): `Assert::guard`
//! continuation across non-block boundaries.
//!
//! The asserted type is read off the CST `TypeTestExpr` node at the test's
//! span (the manifest-read discipline the turbofish and `let`-annotation
//! readers use); the HIR `TypeTest` node carries only the value and negation.

use ck_hir::{ExprId, ExprKind, LocalId, LogicOp, Resolution};
use ck_syntax::{SyntaxKind, TypeTestExpr};

use crate::Ty;
use crate::check::Walker;
use crate::lift::lift_required_type_ref;
use crate::value_turbofish::find_node_with_span;

/// If `stmt_expr` is an `Assert::guard(pred)` call, return its single predicate
/// argument; `None` for any other expression.
///
/// Recognition is by effect-name + op-name off the interner, and what makes
/// that sound is **N2's uniqueness rule**, not any special status of `Assert`:
/// effect names are project-globally unique (E0501 on collision), so at most
/// one effect in a closure is named `Assert` and the probe cannot be ambiguous.
/// It used to be justified differently — `Assert` was a Rust built-in
/// pre-registered ahead of every closure, so it was the *only* effect that
/// could carry the name — and that justification died with the built-in
/// (slice 3a, 2026-08-13): `Assert` is now an ordinary source `effect` in the
/// stdlib, and a closure carrying no `Assert.ck` has no `Assert` at all, which
/// this fn reports honestly as "not a guard".
///
/// The probe is still a probe. The end state is the `OpId` threaded in from
/// the driver seam that already locates `check`/`equal`
/// (`ck_driver::compile::assert_ops`), which needs a handle on the walker; it
/// is deliberately not done here, because `Assert::guard`'s whole shape is
/// pending an owner re-ruling — narrowing needs a *result* at the call site and
/// a send has none (`docs/meta-stream.md`, Open). Threading a handle for an
/// operation whose semantics are about to change would be work done twice.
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
/// residual instead of the type, and — via **De Morgan** — flips `and` into a
/// disjunction and `or` into a conjunction of the flipped operands.
fn recognize(cx: &mut Walker<'_>, pred: ExprId, flip: bool) -> Vec<(LocalId, Ty)> {
    // Match ergonomics bind the (Copy) operand handles as references behind
    // `&self.body`; deref them before the recursive calls take `&mut cx`.
    match &cx.body.expr(pred).kind {
        ExprKind::TypeTest { value, negated } => type_test_delta(cx, pred, *value, *negated ^ flip),
        // Type-algebra `not` (the WORD) — one outstanding negation.
        ExprKind::TypeNeg { operand } => recognize(cx, *operand, !flip),
        // `and` is a conjunction (both sides hold) when un-flipped; under an
        // outstanding `not` it is De Morgan's disjunction `(not p) or (not q)`.
        ExprKind::TypeLogic {
            op: LogicOp::And,
            lhs,
            rhs,
        } => {
            let (lhs, rhs) = (*lhs, *rhs);
            let lhs = recognize(cx, lhs, flip);
            let rhs = recognize(cx, rhs, flip);
            if flip {
                merge_disjunction(&lhs, &rhs)
            } else {
                merge_conjunction(&lhs, &rhs)
            }
        }
        // `or` is a disjunction when un-flipped; under a `not` it is De Morgan's
        // conjunction `(not p) and (not q)` — the case that actually narrows
        // (`not (x is Cat or x is Dog)` ⇒ the residual after removing both).
        ExprKind::TypeLogic {
            op: LogicOp::Or,
            lhs,
            rhs,
        } => {
            let (lhs, rhs) = (*lhs, *rhs);
            let lhs = recognize(cx, lhs, flip);
            let rhs = recognize(cx, rhs, flip);
            if flip {
                merge_conjunction(&lhs, &rhs)
            } else {
                merge_disjunction(&lhs, &rhs)
            }
        }
        // The value-algebra `String` split, now the desugared `==` / `!=`
        // MethodCall (operators B2): `s == EmptyString` is `equals(s, …)` —
        // data-last, so the two operands are `args[0]` and `receiver`. `equals`
        // is the positive case (narrow to `EmptyString`), `not_equals` the
        // negative (narrow to the residual) — recognized by the trait METHOD
        // NAME (id-driven off the interner), never a `BinOp`, and only with no
        // outstanding `not` (the value- and type-algebras never mix).
        ExprKind::MethodCall {
            receiver,
            method,
            args,
            ..
        } if !flip && args.len() == 1 => {
            let (receiver, arg0) = (*receiver, args[0]);
            let split = match cx.interner.resolve(*method) {
                "equals" => Some(false),
                "not_equals" => Some(true),
                _ => None,
            };
            match split {
                Some(negated) => string_split_delta(cx, arg0, receiver, negated),
                None => Vec::new(),
            }
        }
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
/// synthesized type is exactly the `EmptyString` nominal (the well-known id,
/// the `""` literal). `==`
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
    // The `EmptyString` nominal to narrow to — built from the well-known id
    // (`plan_values_02.md` §5). No id in scope → no narrowing (fail-soft).
    let Some(empty_id) = cx.interner.empty_string_id() else {
        return Vec::new();
    };
    let empty = Ty::nominal(empty_id, Vec::new());
    vec![(local, narrow_to(cx, local, empty, negated))]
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
/// Recognized by the well-known `EmptyString` id (`plan_values_02.md` §5), never
/// a name.
fn synthed_empty_string(cx: &Walker<'_>, id: ExprId) -> bool {
    cx.results
        .types
        .get(&id)
        .is_some_and(|ty| crate::lift::is_empty_string_ty(ty, cx.interner))
}

/// Merge two recognized deltas under **conjunction** (`p and q`, or De Morgan's
/// `not (p or q)`): both predicates hold, so a local constrained by *both* sides
/// narrows to the **intersection** of the two types (the leaves common to both),
/// while a local on only one side keeps that side's narrowing. Disjoint
/// constraints intersect to `Nothing` — the conjunction is unsatisfiable, so its
/// continuation is dead (E0720), the same outcome as a residual that empties a
/// local. First-seen order is preserved so the delta reads deterministically.
fn merge_conjunction(lhs: &[(LocalId, Ty)], rhs: &[(LocalId, Ty)]) -> Vec<(LocalId, Ty)> {
    let mut out: Vec<(LocalId, Ty)> = lhs.to_vec();
    for (r, rt) in rhs {
        match out.iter_mut().find(|(l, _)| l == r) {
            Some(slot) => slot.1 = intersect(&slot.1, rt),
            None => out.push((*r, rt.clone())),
        }
    }
    out
}

/// The intersection of two types by leaf membership — the leaves of `a` also
/// present in `b`, re-unioned (collapsing to `Nothing` when the two are
/// disjoint). The dual of [`residual`], which *removes* the shared leaves.
fn intersect(a: &Ty, b: &Ty) -> Ty {
    let b_leaves = leaves(b);
    Ty::union(leaves(a).into_iter().filter(|l| b_leaves.contains(l)))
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

    #[test]
    fn intersect_keeps_only_the_common_leaves() {
        // (Cat or Dog) ∩ (Dog or Bird) = Dog
        assert_eq!(
            intersect(&Ty::union([cat(), dog()]), &Ty::union([dog(), bird()])),
            dog()
        );
    }

    #[test]
    fn intersect_of_disjoint_types_is_nothing() {
        // Cat ∩ Dog = ∅  ⇒  Nothing (an unsatisfiable conjunction).
        assert_eq!(intersect(&cat(), &dog()), Ty::Nothing);
    }

    #[test]
    fn conjunction_intersects_a_doubly_constrained_local() {
        // De Morgan `not (x is Bird or x is Cat)` over Cat|Dog|Bird is the
        // conjunction of the two residuals (Cat|Dog) and (Dog|Bird) ⇒ Dog.
        let x = LocalId(0);
        let merged = merge_conjunction(
            &[(x, Ty::union([cat(), dog()]))],
            &[(x, Ty::union([dog(), bird()]))],
        );
        assert_eq!(merged, vec![(x, dog())]);
    }

    #[test]
    fn conjunction_keeps_distinct_locals_side_by_side() {
        // `x is Cat and y is Dog` narrows each independently.
        let (x, y) = (LocalId(0), LocalId(1));
        let merged = merge_conjunction(&[(x, cat())], &[(y, dog())]);
        assert_eq!(merged, vec![(x, cat()), (y, dog())]);
    }

    #[test]
    fn conjunction_of_disjoint_constraints_empties_the_local() {
        // `x is Cat and x is Dog` is unsatisfiable ⇒ x: Nothing (dead continuation).
        let x = LocalId(0);
        assert_eq!(
            merge_conjunction(&[(x, cat())], &[(x, dog())]),
            vec![(x, Ty::Nothing)]
        );
    }
}
