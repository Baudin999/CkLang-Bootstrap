//! Match typing & exhaustiveness — `TY7`'s core (the union-and-narrowing
//! sliver).
//!
//! The body walker ([`crate::check`]) hands a [`ExprKind::Match`](ck_hir::ExprKind::Match)
//! node here. This module:
//!
//! - synthesizes the **scrutinee**, then for every arm seeds the pattern's
//!   binders into the local table (a type-asserting arm `c: Cat` binds `c` to
//!   `Cat` — the per-arm narrowing this sliver lands), synthesizes the guard
//!   and the body, and types the match to the **union of its arm bodies**
//!   (synthesis-only: the surrounding boundary asserts assignability);
//! - checks **exhaustiveness** over the scrutinee's closed tag set — a missing
//!   tag is **E0719** naming each one. A guarded arm (`when …`) never counts
//!   toward coverage (the guard may fail);
//! - checks **unreachable arms** — a tag already covered by a preceding arm, or
//!   a wildcard `_` after the closed set is fully covered, is **E0721** (the
//!   dual of exhaustiveness; a hard error per the no-warnings principle).
//!
//! **List patterns** take a separate Maranget-style path ([`synth_list_match`]):
//! a list match is exhaustive iff its arms cover the empty list and every
//! cons-length up to an open `[…, ..rest]` tail; a gap fires **E0719** naming
//! the missing shape, and an arm whose whole length class a preceding arm
//! already covers fires **E0721** (the structural dual, [`list_arm_unreachable`]).
//! List coverage is purely structural (over the empty / cons constructors), so
//! element sub-patterns are treated as irrefutable.
//!
//! **Pattern binders are typed** ([`bind_variant_payloads`],
//! [`bind_list_element_binders`]): a variant pattern's positional sub-binder
//! takes the variant's payload type instantiated with the matched tag's args
//! (`Maybe::Some(s)` over `Maybe<Int>` ⇒ `s: Int`, via [`crate::PayloadTypeTable`]),
//! and a list pattern's element binder takes the scrutinee's element type
//! (`[x, ..xs]` over `List<Cat, 8>` ⇒ `x: Cat`; the `..xs` rest binds the
//! scrutinee list type, an element-correct over-approximation of its size).
//!
//! What this module defers (a value still flows, no false diagnostic fires):
//! `Assert::guard` / `String`-`EmptyString` flow narrowing, value-literal
//! coverage, named-payload-variant binders (`Auth { reason }` — record
//! destructuring), and the `..rest` binder's exact (smaller) size bound. Design:
//! `docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`.
//!
//! Free functions over `&mut Walker` (not `Walker` methods) so the body-walker
//! file stays under the R3 per-file line cap, mirroring [`crate::construct`].

use std::collections::HashMap;

use ck_hir::{Arm, Pattern, PatternKind, TypeId};
use ck_span::Span;
use ck_syntax::{PathExpr, SyntaxKind, TypeRef, child_nodes};

use crate::Ty;
use crate::check::Walker;
use crate::diag::{e0719, e0721};
use crate::lift::lift_required_type_ref;
use crate::value_turbofish::find_node_with_span;

/// Type a `match scrutinee { arm* }` node. Returns the union of the arm bodies'
/// types (synthesis-only); the surrounding boundary asserts assignability.
pub(crate) fn synth_match(
    cx: &mut Walker<'_>,
    scrutinee: ck_hir::ExprId,
    arms: &[Arm],
    span: Span,
) -> Ty {
    let scrutinee_ty = cx.synth(scrutinee);

    // A list match is driven by its *patterns* (the empty / cons constructors),
    // not by a closed tag set — so it takes a separate Maranget-style path. A
    // list scrutinee is otherwise a single `Nominal` (`List<T, N>`), which the
    // tag-set path below would wrongly treat as one exhaustive tag.
    if arms_match_list(arms) {
        return synth_list_match(cx, &scrutinee_ty, arms, span);
    }

    let tags = ClosedTags::of(&scrutinee_ty, cx);

    let mut covered: Vec<Ty> = Vec::new();
    let mut covers_all = false;
    let mut body_tys: Vec<Ty> = Vec::with_capacity(arms.len());

    for arm in arms {
        // Seed binders, synth guard + body — always, so the side-table stays
        // total regardless of coverage outcome.
        let cover = process_pattern(cx, &arm.pattern, &scrutinee_ty, &tags);
        if let Some(guard) = arm.guard {
            cx.synth(guard);
        }
        body_tys.push(cx.synth(arm.body));

        // A guarded arm contributes no coverage (the guard may fail) and is
        // never flagged unreachable on coverage grounds.
        if arm.guard.is_some() {
            continue;
        }
        if is_unreachable(&cover, &covered, covers_all, &tags) {
            cx.diagnostics.push(e0721(arm.pattern.span));
        }
        accumulate(&cover, &mut covered, &mut covers_all);
    }

    report_missing(cx, &tags, &covered, covers_all, span);
    Ty::union(body_tys)
}

/// Whether this match is list-shaped: at least one arm is a `[ … ]` list
/// pattern. The empty list `[]` is itself a list pattern, so a match that splits
/// empty-vs-cons is detected even when every cons arm is written `[x, ..xs]`.
fn arms_match_list(arms: &[Arm]) -> bool {
    arms.iter()
        .any(|a| matches!(a.pattern.kind, PatternKind::List { .. }))
}

/// Type a list `match` and check its **structural** exhaustiveness (Maranget
/// over the two list constructors — empty and cons). Element-binder typing is a
/// later sliver: a `[x, ..xs]` binder reads `Unknown` for now, exactly as a
/// variant-payload binder does, so no false diagnostic fires. Returns the union
/// of the arm bodies (synthesis-only), like the tag-set path.
fn synth_list_match(cx: &mut Walker<'_>, scrutinee_ty: &Ty, arms: &[Arm], span: Span) -> Ty {
    let no_tags = ClosedTags(None);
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

/// What a single arm's pattern covers in a list match.
enum ListCover {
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
fn list_cover(pat: &Pattern) -> ListCover {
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
/// structural dual of [`is_unreachable`], fired as **E0721**. Mirrors the
/// tag-set rule against the length space: a residual (`_` / bare binder) is dead
/// once a prior residual ran or the structural space is already exhaustive (the
/// locked "`_` after full coverage is a bad smell" rule, read off the same
/// coverage core as exhaustiveness); a fixed-length arm is dead once that length
/// is already covered by an equal exact arm, an open tail at-or-below it, or a
/// residual; an open arm `[…, ..rest]` (every length ≥ k) is dead only under a
/// wider-or-equal open tail or a residual — finite exact arms can never cover
/// its infinite tail. A guarded arm never reaches here, and a stray non-list
/// pattern (`ListCover::None`) makes no claim, exactly like `Cover::None`.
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

/// Whether `arm`'s coverage is wholly subsumed by what preceding arms covered.
fn is_unreachable(cover: &Cover, covered: &[Ty], covers_all: bool, tags: &ClosedTags) -> bool {
    match cover {
        // A residual (`_` / bare binder) is unreachable once a prior residual
        // ran, or — for a closed scrutinee — once every tag is already covered
        // (the locked "`_` after full coverage is a bad smell" rule).
        Cover::All => covers_all || tags.fully_covered(covered),
        // A tag arm is unreachable when every tag it covers is already covered.
        Cover::Tags(ts) => !ts.is_empty() && ts.iter().all(|t| covered.contains(t)),
        Cover::None => false,
    }
}

/// Fold `cover` into the running coverage state.
fn accumulate(cover: &Cover, covered: &mut Vec<Ty>, covers_all: &mut bool) {
    match cover {
        Cover::All => *covers_all = true,
        Cover::Tags(ts) => {
            for t in ts {
                if !covered.contains(t) {
                    covered.push(t.clone());
                }
            }
        }
        Cover::None => {}
    }
}

/// Fire **E0719** if the scrutinee's closed tag set has members no arm covered
/// (and no residual arm caught them). No-op for an open / unknown scrutinee.
fn report_missing(
    cx: &mut Walker<'_>,
    tags: &ClosedTags,
    covered: &[Ty],
    covers_all: bool,
    span: Span,
) {
    if covers_all {
        return;
    }
    let Some(all) = &tags.0 else { return };
    let missing: Vec<Ty> = all
        .iter()
        .filter(|t| !covered.contains(t))
        .cloned()
        .collect();
    if !missing.is_empty() {
        let diag = e0719(&missing, span, cx.interner);
        cx.diagnostics.push(diag);
    }
}

/// What a single arm's pattern covers, against the scrutinee's tag set.
enum Cover {
    /// A residual — matches every remaining value (`_` or a bare binder).
    All,
    /// A finite set of the scrutinee's tags (a variant head, or a type
    /// assertion whose type's leaves are scrutinee tags). May be empty when the
    /// asserted type is unrelated to the scrutinee.
    Tags(Vec<Ty>),
    /// Contributes no decidable coverage (a list / literal / unresolved
    /// pattern) — deferred to a later sliver.
    None,
}

/// The scrutinee's **closed tag set**, when it has one: a `data` union (every
/// member a variant nominal) or a single nominal. `None` for an open scrutinee
/// (a `String`/`EmptyString` split, a primitive, a list, `Unknown`) — those
/// defer to a later sliver and fire no exhaustiveness diagnostic.
struct ClosedTags(Option<Vec<Ty>>);

impl ClosedTags {
    fn of(scrutinee: &Ty, cx: &Walker<'_>) -> Self {
        let tags = match scrutinee {
            Ty::Union(members) if members.iter().all(is_nominal) => Some(members.clone()),
            Ty::Nominal { .. } => Some(vec![scrutinee.clone()]),
            _ => None,
        };
        let _ = cx;
        ClosedTags(tags)
    }

    /// Every closed tag is in `covered` (and the set is non-empty).
    fn fully_covered(&self, covered: &[Ty]) -> bool {
        self.0
            .as_ref()
            .is_some_and(|tags| !tags.is_empty() && tags.iter().all(|t| covered.contains(t)))
    }

    /// Map each tag's source name to its `Ty`, for resolving a variant head.
    fn by_name(&self, cx: &Walker<'_>) -> HashMap<String, Ty> {
        let mut map = HashMap::new();
        if let Some(tags) = &self.0 {
            for t in tags {
                if let Ty::Nominal { id, .. } = t
                    && let Some(name) = tag_name(cx.interner, *id)
                {
                    map.insert(cx.interner.resolve(name).to_owned(), t.clone());
                }
            }
        }
        map
    }
}

fn is_nominal(t: &Ty) -> bool {
    matches!(t, Ty::Nominal { .. })
}

/// The source name of a tag: a `data` variant's local name (`None` in
/// `Maybe::None`), or — for a plain record scrutinee — the record's own name.
fn tag_name(interner: &ck_hir::Interner, id: TypeId) -> Option<ck_hir::Symbol> {
    if let Some(parent) = interner.variant_parent(id) {
        let info = interner.data_info(parent)?;
        return info
            .variants
            .iter()
            .find(|v| v.type_id == id)
            .map(|v| v.name);
    }
    Some(interner.type_data(id).name)
}

/// Seed the pattern's binders into the local table and return what it covers.
/// A type-asserting pattern's `: Type` and a variant pattern's head path are
/// read off the CST at this pattern's span (the manifest-read discipline the
/// turbofish reader uses).
fn process_pattern(cx: &mut Walker<'_>, pat: &Pattern, scrutinee: &Ty, tags: &ClosedTags) -> Cover {
    match &pat.kind {
        PatternKind::Wildcard => Cover::All,
        PatternKind::Binder(local) => {
            // A bare binder matches anything and takes the scrutinee's type.
            cx.results.locals.insert(*local, scrutinee.clone());
            Cover::All
        }
        PatternKind::TypeAssert { binder } => {
            let asserted = lift_type_assert(cx, pat.span).unwrap_or(Ty::Unknown);
            if let Some(b) = binder {
                cx.results.locals.insert(*b, asserted.clone());
            }
            Cover::Tags(tag_leaves(&asserted, tags))
        }
        PatternKind::Variant { subpatterns } => {
            // The head decides coverage; its positional sub-binders take the
            // variant's payload types, instantiated with the matched tag's args
            // (`Maybe::Some(s)` over `Maybe<Int>` ⇒ `s: Int`).
            match resolve_variant_head(cx, pat.span, tags) {
                Some(tag) => {
                    bind_variant_payloads(cx, subpatterns, &tag);
                    Cover::Tags(vec![tag])
                }
                None => Cover::None,
            }
        }
        PatternKind::List { .. }
        | PatternKind::Rest { .. }
        | PatternKind::Literal
        | PatternKind::Other => Cover::None,
    }
}

/// The leaves of `ty` (its union members, or itself) that are scrutinee tags.
fn tag_leaves(ty: &Ty, tags: &ClosedTags) -> Vec<Ty> {
    let Some(all) = &tags.0 else {
        return Vec::new();
    };
    let leaves: Vec<&Ty> = match ty {
        Ty::Union(members) => members.iter().collect(),
        other => vec![other],
    };
    leaves
        .into_iter()
        .filter(|l| all.contains(l))
        .cloned()
        .collect()
}

/// Lift the `: Type` of a type-asserting pattern at `span`, reading it off the
/// CST exactly as the `let`-annotation reader does.
fn lift_type_assert(cx: &mut Walker<'_>, span: Span) -> Option<Ty> {
    let root = cx.body_cst?;
    let node = find_node_with_span(root, span, SyntaxKind::TypeAssertPattern)?;
    let tref = child_nodes(node).find_map(TypeRef::from_node)?;
    Some(lift_required_type_ref(
        tref,
        cx.src,
        cx.scope,
        cx.interner,
        cx.caller_generics,
    ))
}

/// Resolve a variant pattern's head path (`Maybe::None`) to the scrutinee tag
/// it names, by matching the path's last segment against the tag set. `None`
/// when the head names no scrutinee tag (fail-soft — no coverage, no panic).
fn resolve_variant_head(cx: &Walker<'_>, span: Span, tags: &ClosedTags) -> Option<Ty> {
    let root = cx.body_cst?;
    let node = find_node_with_span(root, span, SyntaxKind::ConsPattern)?;
    let path = child_nodes(node).find(|n| n.kind == SyntaxKind::PathExpr)?;
    let name = PathExpr::from_node(path)?.segments().last()?.text(cx.src);
    tags.by_name(cx).get(name).cloned()
}

/// Seed a variant pattern's positional sub-binders with the variant's payload
/// types, instantiated with the matched tag's type arguments (the payload cache
/// substitutes the scrutinee's args — `Maybe::Some(s)` over `Maybe<Int>` binds
/// `s: Int`). Only a bare [`PatternKind::Binder`] sub-pattern is seeded; a
/// wildcard binds nothing, and a nested / type-asserting sub-pattern keeps its
/// own typing (or stays `Unknown`), so no false type flows. A payload-free or
/// named-payload variant (the cache misses) leaves every sub-binder `Unknown`.
fn bind_variant_payloads(cx: &mut Walker<'_>, subpatterns: &[Pattern], tag: &Ty) {
    let Ty::Nominal { id, args } = tag else {
        return;
    };
    let Some(payloads) = cx.payload_types.instantiate(*id, args) else {
        return;
    };
    for (sub, payload_ty) in subpatterns.iter().zip(payloads) {
        if let PatternKind::Binder(local) = sub.kind {
            cx.results.locals.insert(local, payload_ty);
        }
    }
}

/// Seed a list pattern's element binders from the scrutinee's element type: a
/// fixed element binder (`[x, …]`) takes the element type, and a `..rest`
/// capture takes the scrutinee list type itself (element-correct; its smaller
/// size bound is a deferred refinement — see the module header). Wildcards and
/// nested element patterns are left to their own typing. No-op for a non-list
/// pattern (the bare-binder / wildcard arms are handled by `process_pattern`).
fn bind_list_element_binders(cx: &mut Walker<'_>, pat: &Pattern, scrutinee_ty: &Ty) {
    let PatternKind::List { elements } = &pat.kind else {
        return;
    };
    let elem = list_element_type(scrutinee_ty);
    for e in elements {
        match &e.kind {
            PatternKind::Binder(local) => {
                cx.results.locals.insert(*local, elem.clone());
            }
            PatternKind::Rest {
                binder: Some(local),
            } => {
                cx.results.locals.insert(*local, scrutinee_ty.clone());
            }
            _ => {}
        }
    }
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
    use ck_hir::LocalId;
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
}
