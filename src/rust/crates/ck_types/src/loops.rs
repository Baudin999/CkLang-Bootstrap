//! Loop synthesis — `while<N>` and `for` (MA1.1, the front-end half of
//! plan.md row 14a item (1); `docs/decisions/decisions-scheduler-model.md` "Loops").
//!
//! Both loop forms evaluate to `Unit` — iteration is statement-shaped
//! (`docs/syntax.md` §Loops) — and both are **bounded by construction**:
//! `while<N>` carries its declared bound in the syntax (the HIR CARRIES it
//! for the MA1.2 lowering — the CFG back-edge and the ×N arena-sizing
//! multiplier; no runtime check is built here), and a `for` iterable is
//! either a bounded `List<T, K>` (the bound is in the type) or an integer
//! range with manifest endpoints. Anything unbounded in iterable position is
//! the hard error E0733 — there is NO unbounded loop in the language.
//!
//! **The `for` binder reuses the pattern machinery** exactly as a `let`
//! binder does ([`crate::let_pattern`]): a bare binder takes the element type
//! directly, a destructure routes through the shared irrefutability check
//! (E0731) with each sub-binder's type flowing from the element type — so a
//! `for` and a `let` can never disagree about what a pattern binds.
//!
//! **Ranges are deliberately NOT a first-class type** (the owner's minimal
//! synthesis rule): `a..b` / `a..=b` is consumed HERE, in the iterable slot,
//! with each endpoint required to synthesize `Int` (E0734, fail-soft on
//! `Unknown`); a range anywhere else is E0735 (`crate::check`'s arm). No
//! general Range type exists to design around.

use ck_hir::{ExprId, ExprKind, Pattern, PatternKind};

use crate::check::Walker;
use crate::{Ty, assignable, scalar};

/// Synthesize a `while<N> condition { body }`: the condition must be `Bool`
/// (E0732), the body is walked for totality, and the loop is `Unit`. The
/// declared bound `N` needs no type-stage check — the parser made it
/// mandatory (E0123) and the lowering pass consumes it (MA1.2).
pub(crate) fn synth_while(cx: &mut Walker<'_>, condition: ExprId, body: ExprId) -> Ty {
    let cond_ty = cx.synth(condition);
    let bool_ty = scalar::bool_ty(cx.interner);
    if !assignable(&cond_ty, &bool_ty) {
        let span = cx.body.expr(condition).span;
        cx.diagnostics
            .push(crate::diag::e0732(&cond_ty, span, cx.interner));
    }
    cx.synth(body);
    Ty::Unit
}

/// Synthesize a `for pattern in iterable { body }`: the iterable yields its
/// element type (see [`iterable_element_type`]), the binder pattern binds it
/// under the `let` rules (irrefutability E0731 via the shared
/// [`crate::let_pattern::check_let_pattern`]), the body is walked with the
/// binders in scope, and the loop is `Unit`.
pub(crate) fn synth_for(
    cx: &mut Walker<'_>,
    pattern: &Pattern,
    iterable: ExprId,
    body: ExprId,
) -> Ty {
    let elem_ty = iterable_element_type(cx, iterable);
    match &pattern.kind {
        // The simple binder / wildcard forms mirror the `let` block-walker
        // fast path; `Other` is parser recovery (already diagnosed upstream).
        PatternKind::Binder(local) => {
            cx.results.locals.insert(*local, elem_ty);
        }
        PatternKind::Wildcard | PatternKind::Other => {}
        // A destructure — the shared `let` routine: irrefutability (E0731)
        // plus binder types flowing from the element type.
        _ => crate::let_pattern::check_let_pattern(cx, pattern, &elem_ty),
    }
    cx.synth(body);
    Ty::Unit
}

/// Synthesize a range OUTSIDE its one legal position (the `for` iterable slot
/// consumes ranges directly in [`synth_for`], never routing here): the hard
/// error E0735 — there is no first-class Range value in v0. The endpoints are
/// still walked for side-table totality.
pub(crate) fn synth_range_value(
    cx: &mut Walker<'_>,
    start: ExprId,
    end: ExprId,
    span: ck_span::Span,
) -> Ty {
    cx.synth(start);
    cx.synth(end);
    cx.diagnostics.push(crate::diag::e0735(span));
    Ty::Unknown
}

/// The element type a `for` iterable yields, with the iterable-position
/// diagnostics:
///
/// * a **range** (`a..b` / `a..=b`) — its ONE legal position: each endpoint
///   must synthesize `Int` (E0734), the element type is `Int`. The range node
///   itself gets an `Unknown` side-table entry directly (totality) — it is
///   not a first-class value, so it never routes through the general synth
///   (which would fire E0735).
/// * a **`List<T, K>`-typed expression** — the element type is the nominal's
///   first non-`Value` type argument (the [`crate::check_lit::synth_index_at`]
///   reader shape); the `List` head is recognized by its **canonical `TypeId`**
///   ([`ck_hir::Interner::list_id`]), the same identity
///   [`crate::lift::list_literal_nominal`] resolves — not by its name (rule V6).
///   A list LITERAL lands here too, because it self-types.
/// * an **`Unknown`** iterable — fail-soft, no cascade (the upstream failure
///   was already diagnosed).
/// * anything else — **E0733**, the not-iterable hard error.
fn iterable_element_type(cx: &mut Walker<'_>, iterable: ExprId) -> Ty {
    if let &ExprKind::Range { start, end, .. } = &cx.body.expr(iterable).kind {
        let int = scalar::default_int_ty(cx.interner);
        for endpoint in [start, end] {
            let endpoint_ty = cx.synth(endpoint);
            if !assignable(&endpoint_ty, &int) {
                let span = cx.body.expr(endpoint).span;
                cx.diagnostics
                    .push(crate::diag::e0734(&endpoint_ty, span, cx.interner));
            }
        }
        cx.record_type(iterable, Ty::Unknown);
        return int;
    }
    let iter_ty = cx.synth(iterable);
    match &iter_ty {
        // An `Unknown` iterable was diagnosed upstream: fail-soft, no cascade.
        //
        // The list-literal RECOVERY that used to live here — "read the element
        // type off the first element, because a list literal whose `List<T, N>`
        // head is not in scope synthesizes to `Unknown`" — is deleted
        // (values-determinism). It was compensation for a defect, not a law: a
        // list literal reached `List` through a per-module `scope.lookup` that
        // always missed, so EVERY list literal arrived here as `Unknown` and the
        // `for` binder had to re-derive from the elements what the literal's own
        // type should have carried. A list literal now self-types, so the nominal
        // arm below handles `for x in [10, 11]` directly.
        Ty::Unknown => Ty::Unknown,
        // FOLLOW-UP (values-determinism): this should read the canonical
        // `Interner::list_id()`, not the name — it is a live CLAUDE.md tell #5 /
        // rule-V6 probe shape, and it is the reason "List" is NOT yet in
        // `V6_PROBE_NAMES`. Switching it was MEASURED and blocked on a separate,
        // pre-existing defect: `register_list_id` is last-write-wins (its own doc
        // says "called once"), and in the single-page fixture harness a locally
        // declared `newtype List<T, size>` never reaches it at all — instrumented,
        // the checker saw `id=TypeId(1) name="List" list_id=Some(TypeId(28))`, so
        // an id comparison reports a bounded `List<Int, 4>` as NOT ITERABLE
        // (E0733) in four front-end fixtures. Fixing that is stabilizing the
        // well-known-id registration, which is its own slice; half-fixing it here
        // would trade a name probe for a wrong answer.
        Ty::Nominal { id, args }
            if cx.interner.resolve(cx.interner.type_data(*id).name) == "List" =>
        {
            args.iter()
                .find(|a| !matches!(a, Ty::Value { .. }))
                .cloned()
                .unwrap_or(Ty::Unknown)
        }
        _ => {
            let span = cx.body.expr(iterable).span;
            cx.diagnostics
                .push(crate::diag::e0733(&iter_ty, span, cx.interner));
            Ty::Unknown
        }
    }
}
