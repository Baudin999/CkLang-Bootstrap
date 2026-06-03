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
//! What this sliver defers (a value still flows, no false diagnostic fires):
//! `Assert::guard` / `String`-`EmptyString` flow narrowing, list-pattern
//! (Maranget) exhaustiveness, value-literal coverage, and variant-payload
//! binder typing (a `Maybe::Some(s)` binder reads `Unknown` until TY6's
//! field-lookup threads the payload type). Design:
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
        PatternKind::Variant { .. } => {
            // Payload-binder typing is deferred (an unset binder reads
            // `Unknown`); only the head decides coverage.
            match resolve_variant_head(cx, pat.span, tags) {
                Some(tag) => Cover::Tags(vec![tag]),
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
