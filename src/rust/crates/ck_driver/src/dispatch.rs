//! Compile-time DI — binding each interface effect operation a body calls to the
//! provider `fn` that implements it, by the locked tree-search
//! (`docs/effects.md#resolving-an-effect-to-a-provider`). Split out of
//! [`crate::compile`] so that file stays under the `LoC` cap; the algorithm is the
//! driver's, since it holds the C2 provider table (`ck_lower` must not depend on
//! `ck_resolve`).

use ck_diag::Diagnostic;
use ck_hir::{Interner, Symbol};
use ck_lower::codegen::{AssertOps, OpDispatch};
use ck_lower::floor_ir::{self, ExprKind, Resolution};
use ck_resolve::{ProviderEntry, ProviderTable};
use ck_span::Span;

/// Build the **compile-time DI** dispatch across a set of bodies: every interface
/// effect operation any of them calls (`Log::info` → [`Resolution::Op`]) bound to
/// the provider `fn` that implements it. Each distinct [`ck_hir::OpId`] is
/// resolved once (a shared seen-set across all bodies), so an op called from both
/// the entry body and a user-fn body resolves — and is diagnosed — a single time.
///
/// For each op, tree-search the C2 provider table for its parent effect:
/// - **exactly one** provider implementing the op → use its `FnId`;
/// - **zero** (or a sole provider not implementing the op) → **E0503**;
/// - **two or more** → **E0504** (config tie-break is not implemented yet).
///
/// Returns the `OpId → FnId` map (cleanly-resolved ops only) and any diagnostics.
pub(crate) fn build_op_dispatch(
    bodies: &[&floor_ir::Body],
    providers: &ProviderTable,
    interner: &Interner,
    asserts: AssertOps,
) -> (OpDispatch, Vec<Diagnostic>) {
    let mut dispatch = OpDispatch::new();
    let mut diagnostics = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for body in bodies {
        for expr in body.iter() {
            let ExprKind::Ref(Resolution::Op(op_id)) = expr.kind else {
                continue;
            };
            // Ambient `Assert::*` carries no provider — it lowers directly to the
            // floor soft-assert leaf (P2.1), so it is never provider-dispatched.
            if is_assert_op(op_id, asserts) {
                continue;
            }
            if !seen.insert(op_id) {
                continue;
            }
            let op_data = interner.op_data(op_id);
            let effect = op_data.effect;
            let op_name = op_data.name;
            let candidates = providers.providers(effect);
            let effect_name = interner.resolve(interner.effect_data(effect).name);
            match candidates {
                [] => diagnostics.push(no_provider(effect_name, op_name, expr.span, interner)),
                [only] => match only.op(op_name) {
                    Some(fn_id) => dispatch.insert(op_id, fn_id),
                    None => {
                        diagnostics.push(no_provider(effect_name, op_name, expr.span, interner));
                    }
                },
                many => diagnostics.push(ambiguous_providers(
                    effect_name,
                    op_name,
                    many,
                    expr.span,
                    interner,
                )),
            }
        }
    }

    (dispatch, diagnostics)
}

/// Whether `op` is one of the ambient `Assert::*` soft-ops. Those carry no
/// provider (they lower to the floor soft-assert leaf, P2.1), so dispatch skips
/// them. Factored out so [`build_op_dispatch`] keeps a single decision point.
fn is_assert_op(op: ck_hir::OpId, asserts: AssertOps) -> bool {
    Some(op) == asserts.check || Some(op) == asserts.equal
}

/// Build **E0503**: an interface op (`Effect::op`) whose effect has no provider in
/// the build closure (no `mod … provides Effect`, or its sole provider does not
/// implement the op). The interface has no implementation to dispatch to.
fn no_provider(effect: &str, op: Symbol, span: Span, interner: &Interner) -> Diagnostic {
    let op = interner.resolve(op);
    Diagnostic::error(
        "E0503",
        format!(
            "effect `{effect}` has no provider — calling `{effect}::{op}` cannot \
             resolve; add a `mod … provides {effect}` that implements `{op}`"
        ),
        span,
    )
}

/// Build **E0504**: an interface op whose effect has two-or-more providers. Per
/// the locked algorithm a tie is broken only by the environment's config, and
/// config-based selection is not implemented yet, so an ambiguous interface call
/// is a resolution error for now — name a concrete provider directly instead.
fn ambiguous_providers(
    effect: &str,
    op: Symbol,
    candidates: &[ProviderEntry],
    span: Span,
    interner: &Interner,
) -> Diagnostic {
    let op = interner.resolve(op);
    let names = candidates
        .iter()
        .map(|p| interner.resolve(p.name))
        .collect::<Vec<_>>()
        .join(", ");
    Diagnostic::error(
        "E0504",
        format!(
            "effect `{effect}` has multiple providers ({names}) — calling the \
             interface `{effect}::{op}` is ambiguous; config-based provider \
             selection is not implemented yet, so name a concrete provider \
             directly (e.g. one of: {names})"
        ),
        span,
    )
}
