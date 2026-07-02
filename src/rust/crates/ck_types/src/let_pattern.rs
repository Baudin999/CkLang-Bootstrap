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
//! multi-variant `data`-union pattern, or any list pattern that is not a pure
//! `[..rest]` — is the hard error **E0731** (no warnings; a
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
//! **List irrefutability is decided here, but off the match path's coverage
//! classifier.** A `List<T, N>` value has a *dynamic* length `0..=N` — `N` is a
//! maximum, not a fixed count (`docs/impl/memory-model/arenas.md`, `docs/types.md`
//! "collections carry a maximum size"). So a `let`'s list pattern is irrefutable
//! **iff its [`crate::match_list::ListCover`] is `Open(0)`** — a pure `[..rest]`
//! with zero fixed elements before the rest, which matches every length ≥ 0
//! (including the empty list). Every other list pattern is refutable: a
//! fixed-arity `[a, b]` (`Exact(k)`) matches only length `k` and misses all
//! others; a non-empty-prefix `[a, ..rest]` (`Open(k)`, `k > 0`) misses every
//! length below `k`, including the empty list. Refutability reuses
//! [`crate::match_list::list_cover`] — the one source of list coverage — so a
//! `let` and a `match` can never disagree about what a list pattern covers.
//! Design: `docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`.

use ck_hir::{Pattern, PatternKind};
use ck_syntax::{Pat, SyntaxKind, classify_pat};

use crate::Ty;
use crate::check::Walker;
use crate::field_access::{field_type_of_id, record_field_id};
use crate::value_turbofish::find_node_with_span;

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
        // Lists take the structural rule, not tag-set exhaustiveness — a `let`
        // asks "does this one pattern match every value". A `List<T, N>` value's
        // length is dynamic (`0..=N`), so only a pure `[..rest]` (which matches
        // every length, empty included) is irrefutable; every fixed-arity or
        // non-empty-prefix pattern can miss a length and is E0731.
        PatternKind::List { .. } => {
            crate::match_list::bind_list_element_binders(cx, pat, scrutinee);
            if matches!(scrutinee, Ty::Unknown) {
                return;
            }
            if let Some(reason) = list_refutable_reason(pat) {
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

/// The reason a list pattern is refutable in a `let`, or `None` when it is
/// irrefutable. Decided off [`crate::match_list::list_cover`] — the single
/// source of list coverage — so a `let` and a `match` never disagree:
///
/// * `Open(0)` — a pure `[..rest]` matches every length ≥ 0 (empty included), the
///   one irrefutable list pattern; `None`.
/// * `Exact(k)` — a fixed-arity `[e1, …, ek]` matches only length `k`, but a
///   `List<T, N>` value's length is dynamic (`0..=N`), so it misses every other
///   length regardless of the declared bound. Refutable.
/// * `Open(k)` with `k > 0` — a non-empty-prefix `[e1, …, ek, ..rest]` misses
///   every length below `k`, including the empty list. Refutable.
///
/// Pure (no [`Walker`]) so it is unit-testable. `All` / `None` covers cannot arise
/// for a [`PatternKind::List`] (only bare binders / non-list patterns yield them),
/// so they are treated as irrefutable fail-soft.
fn list_refutable_reason(pat: &Pattern) -> Option<String> {
    match crate::match_list::list_cover(pat) {
        // The one irrefutable list pattern: a pure `[..rest]` (`Open(0)`) matches
        // every length ≥ 0, empty included. `All` / `None` cannot arise for a
        // `PatternKind::List` but are treated as irrefutable fail-soft.
        crate::match_list::ListCover::Open(0)
        | crate::match_list::ListCover::All
        | crate::match_list::ListCover::None => None,
        crate::match_list::ListCover::Exact(k) => {
            let plural = if k == 1 { "" } else { "s" };
            Some(format!(
                "a fixed-arity `[…]` list pattern binding {k} element{plural} matches only a \
                 list of length {k}, but a bounded list's length is dynamic (0..=N) — this \
                 pattern misses every other length"
            ))
        }
        crate::match_list::ListCover::Open(k) => {
            let plural = if k == 1 { "" } else { "s" };
            Some(format!(
                "a `[…, ..rest]` list pattern with {k} fixed element{plural} before the rest \
                 misses every list shorter than {k}, including the empty list `[]`"
            ))
        }
    }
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
    use ck_hir::{LocalId, TypeId};
    use ck_span::{BytePos, FileId, Span};

    fn pat(kind: PatternKind) -> Pattern {
        Pattern {
            kind,
            span: Span::new(FileId(0), BytePos::new(0), BytePos::new(0)),
        }
    }

    fn binder() -> Pattern {
        pat(PatternKind::Binder(LocalId(0)))
    }

    fn rest() -> Pattern {
        pat(PatternKind::Rest { binder: None })
    }

    /// A `let [<elements>] = …` list pattern.
    fn list_pat(elements: Vec<Pattern>) -> Pattern {
        pat(PatternKind::List { elements })
    }

    #[test]
    fn a_pure_rest_pattern_is_irrefutable() {
        // `let [..rest] = xs` matches every list (all lengths ≥ 0, empty
        // included) — the one irrefutable list pattern. `list_cover` = Open(0).
        assert_eq!(list_refutable_reason(&list_pat(vec![rest()])), None);
    }

    #[test]
    fn a_non_empty_prefix_rest_pattern_is_refutable() {
        // `let [a, ..rest] = xs` — Open(1) — misses the empty list `[]`.
        let reason = list_refutable_reason(&list_pat(vec![binder(), rest()]))
            .expect("a `[a, ..rest]` let is refutable — it misses the empty list");
        assert!(reason.contains("empty list"), "reason: {reason}");
    }

    #[test]
    fn a_fixed_arity_two_pattern_is_refutable() {
        // `let [a, b] = xs` — Exact(2) — matches only length 2; a bounded
        // list's length is dynamic (0..=N), so it misses every other length.
        // Refutable regardless of the value's declared bound (2, 3, unbounded).
        let reason = list_refutable_reason(&list_pat(vec![binder(), binder()]))
            .expect("a fixed-arity `[a, b]` let is always refutable");
        assert!(reason.contains("length 2"), "reason: {reason}");
        assert!(reason.contains("dynamic"), "reason: {reason}");
    }

    #[test]
    fn a_fixed_arity_one_pattern_is_refutable_and_singular() {
        // `let [a] = xs` — Exact(1) — uses the singular "1 element".
        let reason = list_refutable_reason(&list_pat(vec![binder()]))
            .expect("a fixed-arity `[a]` let is refutable");
        assert!(reason.contains("binding 1 element "), "reason: {reason}");
    }

    #[test]
    fn an_empty_list_pattern_is_refutable() {
        // `let [] = xs` — Exact(0) — matches only the empty list, misses all else.
        assert!(list_refutable_reason(&list_pat(vec![])).is_some());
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
