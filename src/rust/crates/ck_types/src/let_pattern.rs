//! Irrefutability checking & binder typing for a **destructuring `let`** —
//! `R2c-fe`, the front-end half of destructuring-as-a-language-primitive.
//!
//! Destructuring is a language primitive, not a match-only feature: the
//! [`ck_hir::Pattern`] a `let` binds is the *same* one a `match` arm binds
//! ([`crate::match_check`] / [`crate::match_list`]). A `match` chooses between
//! cases; a `let` binds **unconditionally**, so its pattern must be
//! **irrefutable** — it must match every value of the initializer's type. This
//! module realizes that with the elegant equivalence the design doc names: a
//! pattern is irrefutable **iff `[pattern]` alone is exhaustive** over the
//! value's type, so the tag-set forms (records, variants) drive straight through
//! the same single-arm coverage the exhaustiveness checker uses
//! ([`crate::match_check::single_arm_covers_all`]). A refutable `let` — a
//! multi-variant `data`-union pattern, or a fixed-arity list pattern whose length
//! is not the value's size bound — is the hard error **E0731** (no warnings; a
//! refutable bind belongs in a `match`).
//!
//! **Binder types flow from the value's type.** A record field pattern binds the
//! field's declared type (via the shared [`crate::field_access`] field-type
//! lookup); a list element / `..rest` pattern binds through the same
//! [`crate::match_list::bind_list_element_binders`] a match arm uses; a
//! single-case variant's positional payload binds through the match path's
//! `process_pattern`. So `let Point { x, y } = p; x + 1` sees `x: Int` exactly as
//! the equivalent `match` would.
//!
//! **List irrefutability is decided here, not on the match path.** A `match` over
//! `List<T, N>` must cover every length `0..=N` (Maranget); a `let` instead asks
//! whether the *one* pattern matches every value, so a fixed-arity `[a, b]` is
//! irrefutable exactly against a list whose size bound is that arity, and a
//! `..rest` pattern (which captures whatever tail remains) is always irrefutable.
//! Design: `docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`.

use ck_hir::{Pattern, PatternKind};
use ck_syntax::{Pat, SyntaxKind, classify_pat};

use crate::check::Walker;
use crate::field_access::{field_type_of_id, record_field_id};
use crate::value_turbofish::find_node_with_span;
use crate::{ConstValue, Ty};

/// Check a destructuring `let <pattern> = <value>` (`pattern` is neither a bare
/// [`PatternKind::Binder`] nor a `_` — those are handled directly by the block
/// walker). Seeds every binder's type from `scrutinee` (the value's type) and
/// fires **E0731** — on the pattern's own span — when the pattern is refutable.
///
/// Fail-soft: an [`PatternKind::Other`] (parser recovery) or an [`Ty::Unknown`]
/// scrutinee (an unresolved value) binds what it can but raises no E0731, the
/// no-cascade discipline the rest of the checker follows.
pub(crate) fn check_let_pattern(cx: &mut Walker<'_>, pat: &Pattern, scrutinee: &Ty) {
    match &pat.kind {
        // Parser recovery — already reported upstream; adding E0731 would cascade.
        PatternKind::Other => {}
        // Lists take the structural rule (arity-vs-bound / rest), not tag-set
        // exhaustiveness — a `let` asks "does this one pattern match every value",
        // which for lists is a different question than a `match`'s length cover.
        PatternKind::List { elements } => {
            crate::match_list::bind_list_element_binders(cx, pat, scrutinee);
            if matches!(scrutinee, Ty::Unknown) {
                return;
            }
            if let Some(reason) =
                list_refutable_reason(elements.len(), has_rest(elements), scrutinee)
            {
                cx.diagnostics.push(crate::diag::e0731(
                    scrutinee,
                    &reason,
                    pat.span,
                    cx.interner,
                ));
            }
        }
        // Tag-set forms — records and variants. Coverage (irrefutability) and the
        // variant-payload / type-assert binders come from the shared single-arm
        // exhaustiveness routine; record *field* binders are seeded separately
        // (the match path defers named-payload/record binding).
        _ => {
            let covers_all = crate::match_check::single_arm_covers_all(cx, pat, scrutinee);
            bind_record_fields(cx, pat, scrutinee);
            if !covers_all && !matches!(scrutinee, Ty::Unknown) {
                let reason = tag_refutable_reason(scrutinee);
                cx.diagnostics.push(crate::diag::e0731(
                    scrutinee,
                    &reason,
                    pat.span,
                    cx.interner,
                ));
            }
        }
    }
}

/// Whether a list pattern has a `..rest` element — a pattern that peels a fixed
/// prefix and captures the remaining tail, so it matches every list of at least
/// that prefix length. For a `let`, a rest pattern is treated as irrefutable
/// (any value of the list type fills the prefix or leaves an empty tail).
fn has_rest(elements: &[Pattern]) -> bool {
    elements
        .iter()
        .any(|e| matches!(e.kind, PatternKind::Rest { .. }))
}

/// The reason a list pattern is refutable against `scrutinee`, or `None` when it
/// is irrefutable. A `..rest` pattern is always irrefutable; a fixed-arity
/// `[e1, …, ek]` is irrefutable iff the value's list size bound is exactly `k`
/// (a value of a differently-bounded — or unbounded — list can present a length
/// the pattern does not match). Pure (no [`Walker`]) so it is unit-testable.
fn list_refutable_reason(fixed: usize, has_rest: bool, scrutinee: &Ty) -> Option<String> {
    if has_rest {
        return None;
    }
    let plural = if fixed == 1 { "" } else { "s" };
    match list_size_bound(scrutinee) {
        Some(bound) if u64::try_from(fixed).is_ok_and(|f| f == bound) => None,
        Some(bound) => Some(format!(
            "a `[…]` list pattern binding {fixed} element{plural} matches only a list \
             whose size bound is {fixed}, but the value's bound is {bound}"
        )),
        None => Some(format!(
            "a `[…]` list pattern binding {fixed} element{plural} matches only a fixed \
             length, but the value's list carries no fixed size bound"
        )),
    }
}

/// The compile-time size bound `N` of a `List<T, N>`-shaped scrutinee — its
/// integer value argument. `None` for a scrutinee with no such bound (an
/// unbounded / unknown list, or a non-list type), which the irrefutability rule
/// treats as refutable for a fixed-arity pattern. Pure (unit-testable).
fn list_size_bound(scrutinee: &Ty) -> Option<u64> {
    let Ty::Nominal { args, .. } = scrutinee else {
        return None;
    };
    args.iter().find_map(|a| match a {
        Ty::Value {
            value: ConstValue::Int(n),
            ..
        } => Some(*n),
        _ => None,
    })
}

/// The reason a tag-set (record / variant) pattern is refutable. Reached only
/// when the single-arm coverage was **not** total: a record pattern always
/// covers its sole tag (so never lands here), leaving the multi-variant union —
/// the pattern matches one of several `data` cases.
fn tag_refutable_reason(scrutinee: &Ty) -> String {
    match scrutinee {
        Ty::Union(members) => format!(
            "the pattern matches only one of the {n} cases of this `data` union",
            n = members.len(),
        ),
        _ => "the pattern does not match every value of the type".to_owned(),
    }
}

/// Seed a record-destructure's field binders (`let Point { x, y } = p` ⇒
/// `x: Int`, `y: Int`). Reads the field *names* off the CST at the pattern's
/// span (the manifest-read discipline the variant-head reader uses), resolves
/// each to the record's declared field type, and binds the paired HIR
/// sub-pattern's local. A positional constructor pattern (`Only::Just(v)`) has no
/// field names — its payload binders are seeded by the match path's
/// `process_pattern`, so this is a no-op there. A nested field pattern
/// (`Outer { inner: [a, b] }`) recurses through [`check_let_pattern`], so a
/// nested refutable pattern is itself E0731-checked.
fn bind_record_fields(cx: &mut Walker<'_>, pat: &Pattern, scrutinee: &Ty) {
    let PatternKind::Variant { subpatterns } = &pat.kind else {
        return;
    };
    let Ty::Nominal { id, .. } = scrutinee else {
        return;
    };
    let type_id = *id;
    let Some(root) = cx.body_cst else {
        return;
    };
    let src = cx.src;
    let Some(node) = find_node_with_span(root, pat.span, SyntaxKind::ConsPattern) else {
        return;
    };
    let Pat::Cons(cons) = classify_pat(node) else {
        return;
    };
    // The CST sub-patterns line up 1:1 with the HIR sub-patterns (the resolver
    // lowered them in source order); zip so each field name pairs with its
    // lowered binder.
    for (cst_sub, hir_sub) in cons.subpatterns().zip(subpatterns) {
        let Pat::Field(fp) = classify_pat(cst_sub) else {
            continue; // positional payload — bound by the match path
        };
        let Some(name_tok) = fp.name() else { continue };
        let field_sym = cx.interner.intern(name_tok.text(src));
        let Some(fid) = record_field_id(type_id, field_sym, cx.scope, cx.interner) else {
            continue;
        };
        let field_ty = field_type_of_id(fid, cx.field_types);
        bind_sub(cx, hir_sub, &field_ty);
    }
}

/// Bind one record-field sub-pattern to its field type. A bare binder / wildcard
/// binds (or ignores) directly; a nested destructure recurses through
/// [`check_let_pattern`] against the field type (so a nested refutable pattern
/// is E0731-checked in turn).
fn bind_sub(cx: &mut Walker<'_>, sub: &Pattern, field_ty: &Ty) {
    match &sub.kind {
        PatternKind::Binder(local) => {
            cx.results.locals.insert(*local, field_ty.clone());
        }
        PatternKind::Wildcard | PatternKind::Other => {}
        _ => check_let_pattern(cx, sub, field_ty),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Primitive;
    use ck_hir::{Symbol, TypeId};

    /// A `List<Int, size>`-shaped nominal, mirroring the `match_list` test helper:
    /// element type `Int` plus a `size` value argument.
    fn list_ty(size: u64) -> Ty {
        Ty::nominal(
            TypeId(7),
            vec![
                Ty::Primitive(Primitive::Int),
                Ty::Value {
                    name: Symbol(0),
                    ty: Box::new(Ty::Primitive(Primitive::U16)),
                    value: ConstValue::Int(size),
                },
            ],
        )
    }

    #[test]
    fn a_rest_pattern_is_always_irrefutable() {
        // `let [head, ..rest] = xs` binds a prefix and captures the tail — it
        // matches every list, so no arity check applies.
        assert_eq!(list_refutable_reason(1, true, &list_ty(8)), None);
        assert_eq!(list_refutable_reason(0, true, &list_ty(3)), None);
    }

    #[test]
    fn a_fixed_arity_matching_the_bound_is_irrefutable() {
        // `let [a, b] = xs` over `List<Int, 2>` — arity 2 == bound 2.
        assert_eq!(list_refutable_reason(2, false, &list_ty(2)), None);
    }

    #[test]
    fn a_fixed_arity_below_the_bound_is_refutable() {
        // `let [a, b] = xs` over `List<Int, 3>` — the value may hold 3, which a
        // 2-element pattern cannot match.
        assert!(list_refutable_reason(2, false, &list_ty(3)).is_some());
    }

    #[test]
    fn a_fixed_arity_above_the_bound_is_refutable() {
        // `let [a, b, c] = xs` over `List<Int, 2>`.
        assert!(list_refutable_reason(3, false, &list_ty(2)).is_some());
    }

    #[test]
    fn a_fixed_arity_over_an_unbounded_list_is_refutable() {
        // No `Ty::Value` size argument — an unbounded / unknown list.
        let unbounded = Ty::nominal(TypeId(7), vec![Ty::Primitive(Primitive::Int)]);
        assert!(list_refutable_reason(2, false, &unbounded).is_some());
    }

    #[test]
    fn an_unrecognized_scrutinee_has_no_size_bound() {
        // Opaque / non-list scrutinees carry no bound (fail-soft — the orchestration
        // suppresses E0731 for `Unknown`, but the pure query still reports "none").
        assert_eq!(list_size_bound(&Ty::Unknown), None);
        assert_eq!(list_size_bound(&Ty::Primitive(Primitive::Int)), None);
    }

    #[test]
    fn the_size_bound_is_read_off_the_value_argument() {
        assert_eq!(list_size_bound(&list_ty(5)), Some(5));
    }

    #[test]
    fn a_multi_case_union_reason_names_the_case_count() {
        let union = Ty::union([
            Ty::nominal(TypeId(1), vec![]),
            Ty::nominal(TypeId(2), vec![]),
        ]);
        assert!(tag_refutable_reason(&union).contains('2'));
    }
}
