//! Compile-time DI — binding each interface effect operation a body calls to the
//! provider `fn` that implements it, by the locked tree-search
//! (`docs/effects.md#resolving-an-effect-to-a-provider`). Split out of
//! [`crate::compile`] so that file stays under the `LoC` cap; the algorithm is the
//! driver's, since it holds the C2 provider table (`ck_lower` must not depend on
//! `ck_resolve`).

use ck_codegen::OpDispatch;
use ck_diag::Diagnostic;
use ck_hir::{FnId, Interner, Symbol};
use ck_lower::floor_ir::{self, ExprKind, Resolution};
use ck_resolve::{ProviderEntry, ProviderTable};
use ck_span::Span;

use crate::config::EnvConfig;

/// Build the **compile-time DI** dispatch across a set of bodies: every interface
/// effect operation any of them calls (`Log::info` → [`Resolution::Op`]) bound to
/// the provider `fn` that implements it. Each distinct [`ck_hir::OpId`] is
/// resolved once (a shared seen-set across all bodies), so an op called from both
/// the entry body and a user-fn body resolves — and is diagnosed — a single time.
///
/// For each op, tree-search the C2 provider table for its parent effect:
/// - **exactly one** provider implementing the op → use its `FnId` (config is
///   never consulted — a sole implementation is never a tie to break);
/// - **zero** (or a sole provider not implementing the op) → **E0503**;
/// - **two or more** → consult the active environment's `config` (**E1**): the
///   binding `Effect <- Provider` picks one candidate; an absent / silent config
///   is **E0504**, and a config naming a non-candidate provider is **E0505**.
///
/// `mock_bindings` pre-binds any interface op the driver has already resolved to
/// a bundled `test { }` mock fn (the E2 test path): such an op is dispatched to
/// its mock and **skips the provider tree-search entirely** — a mocked effect
/// needs no production provider (so an effect with no provider, which would be
/// `E0503` in a run, resolves cleanly under test). The production paths pass an
/// empty map, leaving their behavior unchanged. This is where the mock composes
/// with E1: the mock pre-binding pre-empts the sole-impl / config tie-break.
///
/// Returns the `OpId → FnId` map (cleanly-resolved ops only) and any diagnostics.
pub(crate) fn build_op_dispatch(
    bodies: &[&floor_ir::Body],
    providers: &ProviderTable,
    config: &EnvConfig,
    interner: &Interner,
    lowered: &std::collections::HashSet<ck_hir::OpId>,
    mock_bindings: &std::collections::HashMap<ck_hir::OpId, FnId>,
) -> (OpDispatch, Vec<Diagnostic>) {
    let ops = bodies.iter().flat_map(|body| {
        body.iter().filter_map(|expr| match expr.kind {
            ExprKind::Ref(Resolution::Op(op_id)) => Some((op_id, expr.span)),
            _ => None,
        })
    });
    resolve_ops(ops, providers, config, interner, lowered, mock_bindings)
}

/// The **shared DI decision**, over any source of `(OpId, call span)` pairs.
///
/// Two callers feed it, and the whole point is that they cannot disagree:
///
/// - the **emit** path ([`build_op_dispatch`]) walks lowered Floor IR, because
///   that is what it has and it needs the resulting [`OpDispatch`] to emit;
/// - the **check** path ([`crate::load`]) walks the RESOLVED HIR of the app's
///   own bodies, because `ckc check` never lowers anything — and it needs only
///   the diagnostics.
///
/// The decision needs neither IR: an interface call is an [`OpId`] and a span,
/// and everything else is the provider table plus config. Splitting the walk
/// from the decision is what let DI move to `ckc check` without duplicating —
/// or weakening — the locked resolution algorithm. Before it, `ckc check`
/// reported a program clean that `ckc run` refused, which made the failure
/// untestable: the capability matrix has a form for what the front end says and
/// one for what a run does, and nothing for "clean, then the build fails".
///
/// Each distinct op is decided ONCE across all bodies (the shared `seen` set),
/// so an op called from ten places is one diagnostic, not ten.
fn resolve_ops(
    ops: impl IntoIterator<Item = (ck_hir::OpId, Span)>,
    providers: &ProviderTable,
    config: &EnvConfig,
    interner: &Interner,
    lowered: &std::collections::HashSet<ck_hir::OpId>,
    mock_bindings: &std::collections::HashMap<ck_hir::OpId, FnId>,
) -> (OpDispatch, Vec<Diagnostic>) {
    let mut dispatch = OpDispatch::new();
    let mut diagnostics = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for (op_id, span) in ops {
        // A compiler-lowered operation (`Assert::*`, `Panic::raise`) carries no
        // provider by design — the compiler implements it — so it is never
        // provider-dispatched (`super::compile::maps::compiler_lowered_ops`).
        if lowered.contains(&op_id) {
            continue;
        }
        if !seen.insert(op_id) {
            continue;
        }
        // E2: an op bound to a bundled `test { }` mock dispatches straight to
        // the mock fn, ahead of any provider search — a mocked effect has no
        // production provider to find.
        if let Some(&fn_id) = mock_bindings.get(&op_id) {
            dispatch.insert(op_id, fn_id);
            continue;
        }
        let op_data = interner.op_data(op_id);
        let effect = op_data.effect;
        let op_name = op_data.name;
        let candidates = providers.providers(effect);
        let effect_name = interner.resolve(interner.effect_data(effect).name);
        match candidates {
            [] => diagnostics.push(no_provider(effect_name, op_name, span, interner)),
            [only] => match only.op(op_name) {
                Some(fn_id) => dispatch.insert(op_id, fn_id),
                None => {
                    diagnostics.push(unimplemented_op(effect_name, op_name, only, span, interner));
                }
            },
            many => match resolve_via_config(config, effect_name, op_name, many, span, interner) {
                Ok(fn_id) => dispatch.insert(op_id, fn_id),
                Err(diag) => diagnostics.push(diag),
            },
        }
    }

    (dispatch, diagnostics)
}

/// The **check-path** half of DI: the same decision, diagnostics only.
///
/// `ckc check` does not lower, so it has no `OpDispatch` to keep — but the
/// resolution can still fail, and the author is entitled to hear it from the
/// command whose whole job is to say whether the program is well-formed.
pub(crate) fn dispatch_diagnostics(
    ops: impl IntoIterator<Item = (ck_hir::OpId, Span)>,
    providers: &ProviderTable,
    config: &EnvConfig,
    interner: &Interner,
    lowered: &std::collections::HashSet<ck_hir::OpId>,
) -> Vec<Diagnostic> {
    let no_mocks = std::collections::HashMap::new();
    resolve_ops(ops, providers, config, interner, lowered, &no_mocks).1
}

/// Build **E0503** for an effect NOTHING provides: there is no
/// `mod … provides E` and no `actor … provides E` anywhere in the closure.
fn no_provider(effect: &str, op: Symbol, span: Span, interner: &Interner) -> Diagnostic {
    let op = interner.resolve(op);
    Diagnostic::error(
        "E0503",
        format!(
            "effect `{effect}` has no provider — calling `{effect}::{op}` cannot \
             resolve; add a `mod … provides {effect}` (or an \
             `actor … provides {effect}`, if it needs state) that implements `{op}`"
        ),
        span,
    )
}

/// Build **E0503** for an effect that IS provided, by a provider that does not
/// supply this operation.
///
/// This used to share the "has no provider" message, which told an author who
/// had written a provider to go and write one. It names the provider instead,
/// because that is where the fix goes. The provider-side half of the same fact
/// is **E0507**, reported at the `provides` clause; this is the call site's.
fn unimplemented_op(
    effect: &str,
    op: Symbol,
    provider: &ProviderEntry,
    span: Span,
    interner: &Interner,
) -> Diagnostic {
    let op = interner.resolve(op);
    let provider = interner.resolve(provider.name);
    Diagnostic::error(
        "E0503",
        format!(
            "`{provider}` provides effect `{effect}` but does not implement `{op}`, \
             so calling `{effect}::{op}` cannot resolve — see the E0507 reported \
             for `{provider}` for what it is missing and why"
        ),
        span,
    )
}

/// Break a **two-or-more-provider** tie by consulting the active environment's
/// resolution config (**E1**, the locked `project_provider_binding_config`
/// algorithm). The `config { Effect <- Provider }` binding must name one of the
/// effect's candidate providers:
/// - config binds the effect to a candidate implementing the op → use its `FnId`;
/// - config absent, or present but silent on this effect → **E0504**;
/// - config binds the effect to a **non-candidate** provider (unknown, or one
///   that does not provide this effect / this op) → **E0505**.
fn resolve_via_config(
    config: &EnvConfig,
    effect: &str,
    op: Symbol,
    candidates: &[ProviderEntry],
    span: Span,
    interner: &Interner,
) -> Result<FnId, Diagnostic> {
    let Some(selected) = config.provider_for(effect) else {
        return Err(ambiguous_providers(
            effect,
            op,
            candidates,
            config.is_present(),
            span,
            interner,
        ));
    };
    let Some(entry) = candidates
        .iter()
        .find(|p| interner.resolve(p.name) == selected)
    else {
        return Err(config_selects_non_candidate(
            effect, op, selected, candidates, span, interner,
        ));
    };
    entry.op(op).ok_or_else(|| {
        config_selects_non_candidate(effect, op, selected, candidates, span, interner)
    })
}

/// Build **E0504**: an interface op whose effect has two-or-more providers, and
/// the active environment's config did not resolve the tie — either no
/// `config.{env}.ck` exists (`config_present == false`) or it exists but binds no
/// provider for this effect. The fix is a `config { Effect <- Provider }` line
/// (or naming a concrete provider at the call site).
fn ambiguous_providers(
    effect: &str,
    op: Symbol,
    candidates: &[ProviderEntry],
    config_present: bool,
    span: Span,
    interner: &Interner,
) -> Diagnostic {
    let op = interner.resolve(op);
    let names = candidate_names(candidates, interner);
    let cause = if config_present {
        "the active environment's config binds no provider for it"
    } else {
        "no `config.{env}.ck` selects one for this environment"
    };
    Diagnostic::error(
        "E0504",
        format!(
            "effect `{effect}` has multiple providers ({names}) — calling the \
             interface `{effect}::{op}` is ambiguous and {cause}; add a \
             `config {{ {effect} <- <provider> }}` binding (one of: {names}), or \
             name a concrete provider directly at the call site"
        ),
        span,
    )
}

/// Build **E0505**: the active environment's config selects a provider for
/// `effect` that is not among its candidates — the named provider is unknown, or
/// does not `provide` this effect (or this operation). The binding cannot resolve
/// the tie, so it is a clear config error rather than a silent fallback.
fn config_selects_non_candidate(
    effect: &str,
    op: Symbol,
    selected: &str,
    candidates: &[ProviderEntry],
    span: Span,
    interner: &Interner,
) -> Diagnostic {
    let op = interner.resolve(op);
    let names = candidate_names(candidates, interner);
    Diagnostic::error(
        "E0505",
        format!(
            "config selects `{selected}` for effect `{effect}`, but `{selected}` \
             does not provide `{effect}::{op}` — bind `{effect}` to one of its \
             actual providers ({names})"
        ),
        span,
    )
}

/// The candidate providers' names, comma-joined, for a resolution diagnostic.
fn candidate_names(candidates: &[ProviderEntry], interner: &Interner) -> String {
    candidates
        .iter()
        .map(|p| interner.resolve(p.name))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ck_hir::{FnId, Interner, ModuleId, Symbol};
    use ck_span::{BytePos, FileId, Span};

    use super::*;

    /// A dummy call-site span (the diagnostics carry it but the tests assert on
    /// the code, not the location).
    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(0))
    }

    /// One provider named `name`, implementing operation `op` with `fn_id`. The
    /// `module` handle is irrelevant to the tie-break (resolution matches by
    /// name), so a fixed placeholder is used.
    fn provider(interner: &mut Interner, name: &str, op: Symbol, fn_id: FnId) -> ProviderEntry {
        let mut ops = HashMap::new();
        ops.insert(op, fn_id);
        ProviderEntry {
            module: ModuleId(0),
            name: interner.intern(name),
            ops,
        }
    }

    /// Config that names the **second** candidate (not the first in walk order)
    /// resolves the tie to that provider's `fn` — proving the choice is
    /// config-driven, not a positional "pick the first" fallback.
    #[test]
    fn config_selects_the_named_provider_not_the_first() {
        let mut interner = Interner::new();
        let op = interner.intern("info");
        let candidates = [
            provider(&mut interner, "StdoutLog", op, FnId(1)),
            provider(&mut interner, "FileLog", op, FnId(2)),
        ];
        let config = EnvConfig::for_test(&[("Log", "FileLog")], true);

        let resolved = resolve_via_config(&config, "Log", op, &candidates, span(), &interner)
            .expect("config `Log <- FileLog` resolves the tie");
        assert_eq!(resolved, FnId(2), "config `Log <- FileLog` picks FileLog");
    }

    /// No `config.{env}.ck` at all → the two-provider tie is unbroken: **E0504**,
    /// never a silent pick.
    #[test]
    fn absent_config_is_e0504() {
        let mut interner = Interner::new();
        let op = interner.intern("info");
        let candidates = [
            provider(&mut interner, "StdoutLog", op, FnId(1)),
            provider(&mut interner, "FileLog", op, FnId(2)),
        ];
        let config = EnvConfig::default();

        let err = resolve_via_config(&config, "Log", op, &candidates, span(), &interner)
            .expect_err("no config cannot break the tie");
        assert_eq!(err.code, "E0504");
    }

    /// Config present but silent on this effect is also **E0504** — the binding
    /// set does not resolve *this* tie.
    #[test]
    fn present_but_unbound_config_is_e0504() {
        let mut interner = Interner::new();
        let op = interner.intern("info");
        let candidates = [
            provider(&mut interner, "StdoutLog", op, FnId(1)),
            provider(&mut interner, "FileLog", op, FnId(2)),
        ];
        let config = EnvConfig::for_test(&[("Sql", "PgClient")], true);

        let err = resolve_via_config(&config, "Log", op, &candidates, span(), &interner)
            .expect_err("a config that binds another effect cannot break this tie");
        assert_eq!(err.code, "E0504");
    }

    /// Config naming a provider that is not a candidate (unknown, or one that does
    /// not provide this effect) is a clear **E0505** — not a silent fallback to a
    /// real candidate.
    #[test]
    fn config_naming_a_non_candidate_is_e0505() {
        let mut interner = Interner::new();
        let op = interner.intern("info");
        let candidates = [
            provider(&mut interner, "StdoutLog", op, FnId(1)),
            provider(&mut interner, "FileLog", op, FnId(2)),
        ];
        let config = EnvConfig::for_test(&[("Log", "PgClient")], true);

        let err = resolve_via_config(&config, "Log", op, &candidates, span(), &interner)
            .expect_err("PgClient does not provide Log");
        assert_eq!(err.code, "E0505");
    }

    /// Config naming a real candidate that does not implement the *called op* is
    /// also **E0505** (the provider cannot service this call).
    #[test]
    fn config_provider_missing_the_op_is_e0505() {
        let mut interner = Interner::new();
        let info = interner.intern("info");
        let warn = interner.intern("warn");
        // FileLog implements only `warn`, not the called `info`.
        let candidates = [
            provider(&mut interner, "StdoutLog", info, FnId(1)),
            provider(&mut interner, "FileLog", warn, FnId(2)),
        ];
        let config = EnvConfig::for_test(&[("Log", "FileLog")], true);

        let err = resolve_via_config(&config, "Log", info, &candidates, span(), &interner)
            .expect_err("FileLog does not implement info");
        assert_eq!(err.code, "E0505");
    }
}
