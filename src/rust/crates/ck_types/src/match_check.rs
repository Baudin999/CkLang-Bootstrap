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
//! **List patterns** take a separate Maranget-style path in the sibling
//! [`crate::match_list`] module ([`synth_match`] dispatches to it when any arm
//! is a `[ … ]` pattern), split out so both files stay under the R3 per-file
//! line cap.
//!
//! **Pattern binders are typed** ([`bind_variant_payloads`]): a variant
//! pattern's positional sub-binder takes the variant's payload type instantiated
//! with the matched tag's args (`Maybe::Some(s)` over `Maybe<Int>` ⇒ `s: Int`,
//! via [`crate::PayloadTypeTable`]); list element binders are typed on the
//! [`crate::match_list`] path.
//!
//! What this module defers (a value still flows, no false diagnostic fires):
//! `Assert::guard` / `String`-`EmptyString` flow narrowing, value-literal
//! coverage, and named-payload-variant binders (`Auth { reason }` — record
//! destructuring, which rides on TY6's field-lookup machinery). Design:
//! `docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`.
//!
//! Free functions over `&mut Walker` (not `Walker` methods) so the body-walker
//! file stays under the R3 per-file line cap, mirroring [`crate::construct`].

use std::collections::HashMap;

use ck_hir::{Arm, Interner, ItemRef, ModuleScope, Pattern, PatternKind, TypeId};
use ck_span::Span;
use ck_syntax::{PathExpr, SyntaxKind, SyntaxNode, TypeRef, child_nodes};

use crate::Ty;
use crate::check::Walker;
use crate::diag::{e0719, e0721, e0754};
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
        return crate::match_list::synth_list_match(cx, &scrutinee_ty, arms, span);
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
            require_bool_guard(cx, guard);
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

    report_missing(cx, &scrutinee_ty, &tags, &covered, covers_all, span);
    Ty::union(body_tys)
}

/// Synthesize a `when` guard and require it to be `Bool` (**E0754**) — the
/// branch-condition law `while` already carries as E0732. Fail-soft on
/// `Unknown`, which [`crate::assignable`] absorbs, so an unresolved guard never
/// cascades a second diagnostic.
fn require_bool_guard(cx: &mut Walker<'_>, guard: ck_hir::ExprId) {
    let guard_ty = cx.synth(guard);
    let bool_ty = crate::scalar::bool_ty(cx.interner);
    if !crate::assignable(&guard_ty, &bool_ty) {
        let span = cx.body.expr(guard).span;
        cx.diagnostics.push(e0754(&guard_ty, span, cx.interner));
    }
}

/// Whether this match is list-shaped: at least one arm is a `[ … ]` list
/// pattern. The empty list `[]` is itself a list pattern, so a match that splits
/// empty-vs-cons is detected even when every cons arm is written `[x, ..xs]`.
fn arms_match_list(arms: &[Arm]) -> bool {
    arms.iter()
        .any(|a| matches!(a.pattern.kind, PatternKind::List { .. }))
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
    scrutinee: &Ty,
    tags: &ClosedTags,
    covered: &[Ty],
    covers_all: bool,
    span: Span,
) {
    if covers_all {
        return;
    }
    // The `Error` existential is the one **open** set in the type system: its
    // concrete-type set is total only at link time, so static exhaustiveness has
    // no closed set to walk. A match on it must therefore carry a `_` arm
    // (E0719, specialized) — the locked open-set rule
    // (`docs/impl/type-system/TY8-or-surface-and-panic-payloads.md`). A closed
    // `data … composes Error` union is unaffected: it is a normal closed tag set.
    if matches!(scrutinee, Ty::Existential(_)) {
        cx.diagnostics.push(crate::diag::e0719_existential(span));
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
pub(crate) enum Cover {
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
pub(crate) struct ClosedTags(Option<Vec<Ty>>);

impl ClosedTags {
    /// The empty tag set — an open scrutinee with no closed coverage. The list
    /// path ([`crate::match_list`]) seeds its arms against this (a list match's
    /// coverage is structural, never tag-set driven).
    pub(crate) fn none() -> Self {
        ClosedTags(None)
    }

    fn of(scrutinee: &Ty, cx: &Walker<'_>) -> Self {
        // A scalar leaf (`Int`, `u8`, …) is an ordinary nominal but NOT a
        // closed tag set — its inhabitants are its values, not its identity,
        // so a scalar match stays open (exactly the pre-collapse behavior of
        // the scalar primitives).
        let is_tag = |t: &Ty| match t {
            Ty::Nominal { id, .. } => !cx.interner.is_leaf(*id),
            _ => false,
        };
        let tags = match scrutinee {
            Ty::Union(members) if members.iter().all(is_tag) => Some(members.clone()),
            Ty::Nominal { .. } if is_tag(scrutinee) => Some(vec![scrutinee.clone()]),
            _ => None,
        };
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
/// turbofish reader uses). Shared with the list path ([`crate::match_list`]),
/// which seeds a list arm's whole-list binder through the same routine.
pub(crate) fn process_pattern(
    cx: &mut Walker<'_>,
    pat: &Pattern,
    scrutinee: &Ty,
    tags: &ClosedTags,
) -> Cover {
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

/// Whether `pat` **alone** exhaustively covers `scrutinee` — the single-arm
/// exhaustiveness equivalence a `let` binding relies on for irrefutability
/// (`docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`). A `let`
/// pattern is irrefutable iff a one-arm `match scrutinee { pat -> … }` would be
/// exhaustive over the scrutinee's closed tag set: a residual (`_` / bare
/// binder) covers everything; a record / single-case-variant pattern covers the
/// sole tag; a multi-variant `data`-union pattern covers only some tags, so it
/// does **not**. Runs the shared [`process_pattern`], so a variant pattern's
/// positional payload binders (and a type-assert binder) are seeded as a
/// side effect — the same binding a match arm gets. The list path is separate
/// (list irrefutability is structural, decided in [`crate::let_pattern`]).
pub(crate) fn single_arm_covers_all(cx: &mut Walker<'_>, pat: &Pattern, scrutinee: &Ty) -> bool {
    let tags = ClosedTags::of(scrutinee, cx);
    match process_pattern(cx, pat, scrutinee, &tags) {
        Cover::All => true,
        Cover::Tags(ts) => tags.fully_covered(&ts),
        Cover::None => false,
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

/// Resolve a **variant match-arm pattern head** (`Color::Red`,
/// `Maybe::Some(x)` — the head path, subpatterns ignored) to the variant's own
/// [`TypeId`], reading its path off the body CST at the pattern's span — the
/// manifest-read discipline [`read_call_turbofish_type`](crate::read_call_turbofish_type)
/// uses for a turbofish. The driver folds this `TypeId` into the lowering
/// pass's `VariantFacts` (R2d tags; LC5 payload layouts): the head `TypeId` is
/// *not* in the HIR (a variant pattern carries only its subpatterns), and
/// `ck_lower` must not depend on `ck_resolve`, so the driver reads the head
/// here and hands the facts down.
///
/// The two-segment form (`Type::Variant`) is resolved by the same head law
/// `ck_resolve::paths` applies: the current module's scope first, then the
/// project-global nominal roster ([`Interner::nominal_id`]) — global
/// uniqueness makes an unqualified sibling-module `data` head unambiguous.
/// Any other shape (a `Mod::Type::Variant` path, a malformed pattern)
/// returns `None`. `body_cst` is the body's CST root, `pattern_span` the
/// lowered [`Pattern`]'s span (which equals the CST `ConsPattern` span by
/// the projection invariant).
#[must_use]
pub fn read_variant_pattern_head(
    body_cst: &SyntaxNode,
    pattern_span: Span,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<TypeId> {
    let node = find_node_with_span(body_cst, pattern_span, SyntaxKind::ConsPattern)?;
    let path = child_nodes(node).find(|n| n.kind == SyntaxKind::PathExpr)?;
    let segments: Vec<_> = PathExpr::from_node(path)?.segments().collect();
    let [parent, variant] = segments.as_slice() else {
        return None;
    };
    let parent_sym = interner.intern(parent.text(src));
    let variant_sym = interner.intern(variant.text(src));
    let parent_id = match scope.lookup(parent_sym).map(|entry| entry.item) {
        Some(ItemRef::Type(id)) => id,
        Some(_) => return None,
        None => interner.nominal_id(parent_sym)?,
    };
    interner
        .data_info(parent_id)?
        .variants
        .iter()
        .find(|v| v.name == variant_sym)
        .map(|v| v.type_id)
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
