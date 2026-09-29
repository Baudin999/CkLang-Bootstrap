//! Structural list-match typing & exhaustiveness — `TY7`'s list path, split out
//! of [`crate::match_check`] (the tag-set path) so both files stay under the R3
//! per-file line cap, mirroring [`crate::check_block`] / [`crate::construct`].
//!
//! A list match is driven by its **patterns** (the empty / cons constructors),
//! not by a closed tag set, so [`synth_list_match`] takes a separate
//! Maranget-style path: a list match is exhaustive iff its arms cover the empty
//! list and every cons-length up to an open `[…, ..rest]` tail; a gap fires
//! **E0719** naming the missing shape ([`list_missing_case`]), and an arm whose
//! whole length class a preceding arm already covers fires **E0721** (the
//! structural dual, [`list_arm_unreachable`]). List coverage is purely
//! structural over the empty / cons constructors, so element sub-patterns are
//! treated as irrefutable.
//!
//! **List element binders are typed** ([`bind_list_element_binders`]): a
//! fixed element binder takes the scrutinee's element type (`[x, ..xs]` over
//! `List<Cat, 8>` ⇒ `x: Cat`), and the `..xs` rest binds the tail list type
//! with its size bound reduced by the fixed head count (`xs: List<Cat, 7>`).
//! Design: `docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`.

use ck_hir::{Arm, IntOp, LeafRepr, Pattern, PatternKind, fold_int};
use ck_span::Span;

use crate::check::Walker;
use crate::diag::e0721;
use crate::match_check::{ClosedTags, process_pattern};
use crate::{ConstValue, Ty};

/// Type a list `match` and check its **structural** exhaustiveness (Maranget
/// over the two list constructors — empty and cons). Returns the union of the
/// arm bodies (synthesis-only), like the tag-set path.
pub(crate) fn synth_list_match(
    cx: &mut Walker<'_>,
    scrutinee_ty: &Ty,
    arms: &[Arm],
    span: Span,
) -> Ty {
    let no_tags = ClosedTags::none();
    let mut body_tys: Vec<Ty> = Vec::with_capacity(arms.len());
    // The covered length set, split into exact lengths and the smallest "cons
    // tail" an open arm (`[…, ..rest]`) covers — every length ≥ that is caught.
    let mut exact: Vec<usize> = Vec::new();
    let mut min_open: Option<usize> = None;
    let mut covers_all = false;

    for arm in arms {
        // Seed binders (a bare binder / wildcard arm binds the whole list) and
        // synth the guard + body unconditionally — totality of the side-table.
        let _ = process_pattern(cx, &arm.pattern, scrutinee_ty, &no_tags);
        // A `[x, ..xs]` arm's element / rest binders take the element type.
        bind_list_element_binders(cx, &arm.pattern, scrutinee_ty);
        if let Some(guard) = arm.guard {
            cx.synth(guard);
        }
        body_tys.push(cx.synth(arm.body));

        // A guarded arm contributes no coverage (the guard may fail) and is
        // never flagged unreachable on coverage grounds.
        if arm.guard.is_some() {
            continue;
        }
        let cover = list_cover(&arm.pattern);
        // Reachability is judged against the coverage **before** this arm — the
        // tag-set path's `is_unreachable`-then-`accumulate` order, for lists.
        if list_arm_unreachable(&cover, &exact, min_open, covers_all) {
            cx.diagnostics.push(e0721(arm.pattern.span));
        }
        match cover {
            ListCover::All => covers_all = true,
            ListCover::Exact(n) => {
                if !exact.contains(&n) {
                    exact.push(n);
                }
            }
            ListCover::Open(min) => {
                min_open = Some(min_open.map_or(min, |m| m.min(min)));
            }
            ListCover::None => {}
        }
    }

    // Fail-soft: don't cascade a spurious "non-exhaustive" onto already-broken
    // input — the same no-cascade discipline `Unknown` enforces elsewhere.
    // Suppress when the scrutinee type is `Unknown` (an unresolved / unbounded
    // `List<T>`, mirroring the tag-set path's `ClosedTags::of` skip) or when an
    // arm failed to lower (a parse-error recovery node leaves coverage partial).
    let broken = matches!(scrutinee_ty, Ty::Unknown)
        || arms
            .iter()
            .any(|a| matches!(a.pattern.kind, PatternKind::Other));
    if !broken && let Some(missing) = list_missing_case(&exact, min_open, covers_all) {
        cx.diagnostics.push(crate::diag::e0719_list(&missing, span));
    }
    Ty::union(body_tys)
}

/// What a single arm's pattern covers in a list match. `pub(crate)` because it
/// is also the **single source of list coverage** for a destructuring `let`:
/// [`crate::let_pattern`] reads a `let`'s list pattern through [`list_cover`]
/// and calls it irrefutable exactly when the cover is `Open(0)` (a pure
/// `[..rest]`), so match-arm coverage and let-irrefutability can never diverge.
pub(crate) enum ListCover {
    /// A residual — `_` or a bare binder matches every list.
    All,
    /// A fixed-length list pattern with no `..rest`, matching exactly that length.
    Exact(usize),
    /// An open `[…, ..rest, …]` pattern, matching every length ≥ its fixed count.
    Open(usize),
    /// Not a list-coverage shape (a stray non-list pattern in a list match).
    None,
}

/// Classify a pattern's list coverage. A `[…]` with no `..rest` element matches
/// exactly its element count; one *with* a rest matches every length ≥ the
/// non-rest count. Element sub-patterns are treated as irrefutable: list
/// exhaustiveness is purely structural over the empty / cons constructors
/// (`docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`), so a refined
/// element like `[x: Cat, ..]` still covers its whole length class.
///
/// `pub(crate)` so the destructuring-`let` irrefutability check
/// ([`crate::let_pattern`]) decides list refutability off this *same*
/// classifier rather than a forked notion.
pub(crate) fn list_cover(pat: &Pattern) -> ListCover {
    match &pat.kind {
        PatternKind::Wildcard | PatternKind::Binder(_) => ListCover::All,
        PatternKind::List { elements } => {
            let rests = elements
                .iter()
                .filter(|e| matches!(e.kind, PatternKind::Rest { .. }))
                .count();
            let fixed = elements.len() - rests;
            if rests == 0 {
                ListCover::Exact(fixed)
            } else {
                ListCover::Open(fixed)
            }
        }
        _ => ListCover::None,
    }
}

/// Whether a list arm's coverage is wholly subsumed by the preceding arms — the
/// structural dual of [`crate::match_check`]'s tag-set unreachability, fired as
/// **E0721**. Mirrors the tag-set rule against the length space: a residual
/// (`_` / bare binder) is dead once a prior residual ran or the structural space
/// is already exhaustive (the locked "`_` after full coverage is a bad smell"
/// rule, read off the same coverage core as exhaustiveness); a fixed-length arm
/// is dead once that length is already covered by an equal exact arm, an open
/// tail at-or-below it, or a residual; an open arm `[…, ..rest]` (every length ≥
/// k) is dead only under a wider-or-equal open tail or a residual — finite exact
/// arms can never cover its infinite tail. A guarded arm never reaches here, and
/// a stray non-list pattern (`ListCover::None`) makes no claim.
fn list_arm_unreachable(
    cover: &ListCover,
    exact: &[usize],
    min_open: Option<usize>,
    covers_all: bool,
) -> bool {
    match cover {
        ListCover::All => covers_all || list_missing_case(exact, min_open, false).is_none(),
        ListCover::Exact(n) => covers_all || exact.contains(n) || min_open.is_some_and(|m| *n >= m),
        ListCover::Open(k) => covers_all || min_open.is_some_and(|m| m <= *k),
        ListCover::None => false,
    }
}

/// The smallest list shape no arm covers, or `None` when the match is
/// exhaustive. A bare-binder/`_` arm covers everything; otherwise coverage is
/// the union of the exact lengths and (if any open arm exists) every length ≥
/// its smallest fixed count. The smallest uncovered length is reported as the
/// missing case — a specific length below an open tail, or the open tail itself
/// when no `..rest` arm bounds the list.
fn list_missing_case(exact: &[usize], min_open: Option<usize>, covers_all: bool) -> Option<String> {
    if covers_all {
        return None;
    }
    // An open arm catches every length ≥ `m`; the match is then exhaustive iff
    // each shorter length `0..m` is covered exactly. Report the first gap.
    if let Some(m) = min_open {
        return (0..m)
            .find(|n| !exact.contains(n))
            .map(describe_list_length);
    }
    // No open arm: every length beyond the largest exact one is uncovered.
    // Report the first gap below the max, else the unbounded tail. With no exact
    // arm either (e.g. only guarded arms) the empty list is the smallest gap.
    let Some(mx) = exact.iter().copied().max() else {
        return Some(describe_list_length(0));
    };
    Some(
        (0..mx)
            .find(|n| !exact.contains(n))
            .map_or_else(|| describe_list_tail(mx + 1), describe_list_length),
    )
}

/// Render a missing exact-length list shape for the E0719 message.
fn describe_list_length(n: usize) -> String {
    match n {
        0 => "an empty list `[]`".to_owned(),
        1 => "a list of 1 element".to_owned(),
        _ => format!("a list of {n} elements"),
    }
}

/// Render a missing unbounded-tail shape (every length ≥ `from`) for the message.
fn describe_list_tail(from: usize) -> String {
    format!("a list of {from} or more elements (add a `..rest` arm)")
}

/// Seed a list pattern's element binders from the scrutinee's element type: a
/// fixed element binder (`[x, …]`) takes the element type, and a `..rest`
/// capture takes the scrutinee list type with its size bound reduced by the
/// `k` fixed (non-rest) elements the pattern peels off — `[a, ..rest]` over
/// `List<T, 8>` binds `rest: List<T, 7>` (a value of `List<T, 8>` holds ≤ 8
/// elements, so after matching one fixed head the tail holds ≤ 7). Wildcards
/// and nested element patterns are left to their own typing. No-op for a
/// non-list pattern (the bare-binder / wildcard arms are handled by
/// `process_pattern`).
///
/// `pub(crate)` because destructuring is a **language primitive**: an
/// irrefutable `let [a, ..rest] = xs` binds its element / rest locals through
/// this same routine ([`crate::let_pattern`]) that a `[a, ..rest]` match arm
/// does, so the element / rest binder types stay identical across the two forms.
pub(crate) fn bind_list_element_binders(cx: &mut Walker<'_>, pat: &Pattern, scrutinee_ty: &Ty) {
    let PatternKind::List { elements } = &pat.kind else {
        return;
    };
    let elem = list_element_type(scrutinee_ty);
    let fixed = elements
        .iter()
        .filter(|e| !matches!(e.kind, PatternKind::Rest { .. }))
        .count();
    for e in elements {
        match &e.kind {
            PatternKind::Binder(local) => {
                cx.results.locals.insert(*local, elem.clone());
            }
            PatternKind::Rest {
                binder: Some(local),
            } => {
                cx.results
                    .locals
                    .insert(*local, list_rest_type(scrutinee_ty, fixed));
            }
            _ => {}
        }
    }
}

/// The scrutinee list type with its size bound reduced by `fixed` — the type a
/// `..rest` capture binds. A list value of `List<T, N>` holds at most `N`
/// elements; peeling off `fixed` non-rest positional patterns leaves a tail of
/// at most `N - fixed`, so the rest binder is `List<T, N - fixed>` (the
/// `Ty::Value` size argument decremented by the one exact fold at the `Size`
/// word, [`ck_hir::fold_int`]). The reduction is by value, mirroring the
/// invariance of every other type argument: `List<T, 7>` and `List<T, 8>` are
/// distinct types. More fixed heads than the bound is a pattern that never
/// matches, and `N - fixed` has no `Size` answer: the rest binder has no type
/// (`Unknown`), never a saturated 0. Fail-soft: a non-nominal scrutinee, or a
/// `fixed` of 0 (a bare `[..rest]`), returns the scrutinee type unchanged.
fn list_rest_type(scrutinee: &Ty, fixed: usize) -> Ty {
    let Ty::Nominal { id, args } = scrutinee else {
        return scrutinee.clone();
    };
    let mut reduced = Vec::with_capacity(args.len());
    for a in args {
        reduced.push(match a {
            Ty::Value {
                name,
                ty,
                value: ConstValue::Int(n),
            } => {
                let Some(rest) = size_minus(*n, fixed) else {
                    return Ty::Unknown;
                };
                Ty::Value {
                    name: *name,
                    ty: ty.clone(),
                    value: ConstValue::Int(rest),
                }
            }
            other => other.clone(),
        });
    }
    Ty::nominal(*id, reduced)
}

/// `n - fixed` at the `Size` word, or `None` when it has no answer there.
fn size_minus(n: u64, fixed: usize) -> Option<u64> {
    let size = LeafRepr::unsigned_word(64);
    let n = size.hold(i128::from(n)).ok()?;
    let fixed = size.hold(i128::try_from(fixed).ok()?).ok()?;
    u64::try_from(size.read(fold_int(IntOp::Sub, size, n, fixed).ok()?)).ok()
}

/// The element type of a list scrutinee — its first non-value type argument
/// (`List<Int, 8>` ⇒ `Int`; the `8` is a `Ty::Value` size, skipped). `Unknown`
/// for a non-nominal scrutinee or one with no type argument (fail-soft).
fn list_element_type(scrutinee: &Ty) -> Ty {
    match scrutinee {
        Ty::Nominal { args, .. } => args
            .iter()
            .find(|a| !matches!(a, Ty::Value { .. }))
            .cloned()
            .unwrap_or(Ty::Unknown),
        _ => Ty::Unknown,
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

    fn list_cover_kind(elements: Vec<Pattern>) -> ListCover {
        list_cover(&pat(PatternKind::List { elements }))
    }

    #[test]
    fn residual_patterns_cover_every_list() {
        assert!(matches!(
            list_cover(&pat(PatternKind::Wildcard)),
            ListCover::All
        ));
        assert!(matches!(list_cover(&binder()), ListCover::All));
    }

    #[test]
    fn fixed_list_patterns_cover_their_exact_length() {
        assert!(matches!(list_cover_kind(vec![]), ListCover::Exact(0)));
        assert!(matches!(
            list_cover_kind(vec![binder()]),
            ListCover::Exact(1)
        ));
        assert!(matches!(
            list_cover_kind(vec![binder(), binder()]),
            ListCover::Exact(2)
        ));
    }

    #[test]
    fn rest_patterns_cover_an_open_tail_from_their_fixed_count() {
        // `[..rest]` → every length ≥ 0; `[x, ..rest]` → ≥ 1; `[x, y, ..]` → ≥ 2.
        assert!(matches!(list_cover_kind(vec![rest()]), ListCover::Open(0)));
        assert!(matches!(
            list_cover_kind(vec![binder(), rest()]),
            ListCover::Open(1)
        ));
        assert!(matches!(
            list_cover_kind(vec![binder(), binder(), rest()]),
            ListCover::Open(2)
        ));
    }

    #[test]
    fn non_list_pattern_yields_no_list_coverage() {
        assert!(matches!(
            list_cover(&pat(PatternKind::Literal)),
            ListCover::None
        ));
    }

    #[test]
    fn a_residual_arm_makes_the_match_exhaustive() {
        assert_eq!(list_missing_case(&[], None, true), None);
    }

    #[test]
    fn empty_plus_open_cons_is_exhaustive() {
        // `[]` + `[x, ..rest]`  ⇒  lengths 0 and ≥1 covered.
        assert_eq!(list_missing_case(&[0], Some(1), false), None);
    }

    #[test]
    fn open_cons_without_empty_misses_the_empty_list() {
        // `[x, ..rest]` alone leaves length 0 uncovered.
        assert_eq!(
            list_missing_case(&[], Some(1), false).as_deref(),
            Some("an empty list `[]`")
        );
    }

    #[test]
    fn a_gap_below_the_open_tail_is_reported_by_length() {
        // exact {0, 2}, open ≥3  ⇒  length 1 is the gap.
        assert_eq!(
            list_missing_case(&[0, 2], Some(3), false).as_deref(),
            Some("a list of 1 element")
        );
    }

    #[test]
    fn no_open_arm_leaves_the_tail_uncovered() {
        // `[]` + `[x]` with no `..rest`  ⇒  lengths ≥2 uncovered.
        assert_eq!(
            list_missing_case(&[0, 1], None, false).as_deref(),
            Some("a list of 2 or more elements (add a `..rest` arm)")
        );
    }

    #[test]
    fn no_open_arm_reports_a_lower_gap_before_the_tail() {
        // exact {0, 2}, no open  ⇒  the smaller gap (length 1) wins over the tail.
        assert_eq!(
            list_missing_case(&[0, 2], None, false).as_deref(),
            Some("a list of 1 element")
        );
    }

    #[test]
    fn no_arms_at_all_miss_the_empty_list() {
        assert_eq!(
            list_missing_case(&[], None, false).as_deref(),
            Some("an empty list `[]`")
        );
    }

    #[test]
    fn a_residual_after_full_structural_coverage_is_unreachable() {
        // `[]` + `[x, ..rest]` already cover every list, so a trailing `_` is dead.
        assert!(list_arm_unreachable(&ListCover::All, &[0], Some(1), false));
    }

    #[test]
    fn a_residual_after_a_prior_residual_is_unreachable() {
        assert!(list_arm_unreachable(&ListCover::All, &[], None, true));
    }

    #[test]
    fn a_residual_with_a_remaining_gap_is_reachable() {
        // `[x, ..rest]` alone still misses `[]`, so a following `_` is live.
        assert!(!list_arm_unreachable(&ListCover::All, &[], Some(1), false));
    }

    #[test]
    fn a_duplicate_exact_length_is_unreachable() {
        // length 1 already covered exactly.
        assert!(list_arm_unreachable(
            &ListCover::Exact(1),
            &[0, 1],
            None,
            false
        ));
    }

    #[test]
    fn an_exact_length_under_an_open_tail_is_unreachable() {
        // open ≥1 already catches length 2.
        assert!(list_arm_unreachable(
            &ListCover::Exact(2),
            &[],
            Some(1),
            false
        ));
    }

    #[test]
    fn a_fresh_exact_length_is_reachable() {
        // length 2 not yet covered (exact {0,1}, no open tail).
        assert!(!list_arm_unreachable(
            &ListCover::Exact(2),
            &[0, 1],
            None,
            false
        ));
    }

    #[test]
    fn an_open_tail_under_a_wider_open_tail_is_unreachable() {
        // a prior `[..rest]` (≥0) subsumes a later `[x, ..rest]` (≥1).
        assert!(list_arm_unreachable(
            &ListCover::Open(1),
            &[],
            Some(0),
            false
        ));
    }

    #[test]
    fn a_narrower_open_tail_is_reachable() {
        // a prior `[x, ..rest]` (≥1) does not subsume a later `[..rest]` (≥0).
        assert!(!list_arm_unreachable(
            &ListCover::Open(0),
            &[],
            Some(1),
            false
        ));
    }

    #[test]
    fn a_stray_non_list_pattern_is_never_unreachable() {
        assert!(!list_arm_unreachable(&ListCover::None, &[], None, true));
    }

    fn list_ty(elem: Ty, size: u64) -> Ty {
        use ck_hir::Symbol;
        Ty::nominal(
            TypeId(7),
            vec![
                elem,
                Ty::Value {
                    name: Symbol(0),
                    ty: Box::new(Ty::nominal(TypeId(90), vec![])),
                    value: ConstValue::Int(size),
                },
            ],
        )
    }

    #[test]
    fn rest_reduces_the_size_bound_by_the_fixed_head_count() {
        // `[x, ..rest]` over `List<Cat, 8>`  ⇒  rest: List<Cat, 7>.
        let cat = Ty::nominal(TypeId(1), vec![]);
        assert_eq!(list_rest_type(&list_ty(cat.clone(), 8), 1), list_ty(cat, 7));
    }

    #[test]
    fn a_bare_rest_keeps_the_full_size_bound() {
        // `[..rest]`  ⇒  fixed = 0, the tail can be the whole list.
        let cat = Ty::nominal(TypeId(1), vec![]);
        assert_eq!(list_rest_type(&list_ty(cat.clone(), 8), 0), list_ty(cat, 8));
    }

    #[test]
    fn a_rest_past_the_bound_has_no_type() {
        // More fixed heads than the bound can never match, and `2 - 5` has no
        // `Size` answer: no type, never a saturated 0.
        let cat = Ty::nominal(TypeId(1), vec![]);
        assert_eq!(list_rest_type(&list_ty(cat.clone(), 2), 5), Ty::Unknown);
        assert_eq!(list_rest_type(&list_ty(cat.clone(), 2), 2), list_ty(cat, 0));
    }

    #[test]
    fn rest_of_a_non_nominal_scrutinee_is_unchanged() {
        assert_eq!(list_rest_type(&Ty::Unknown, 3), Ty::Unknown);
    }
}
