//! Compile-time DI — binding each interface effect operation a body calls to the
//! provider `fn` that implements it, by the locked tree-search
//! (`docs/effects.md#resolving-an-effect-to-a-provider`). Split out of
//! [`crate::compile`] so that file stays under the `LoC` cap; the algorithm is the
//! driver's, since it holds the C2 provider table (`ck_lower` must not depend on
//! `ck_resolve`).

use ck_codegen::OpDispatch;
use ck_diag::Diagnostic;
use ck_hir::{FnId, Interner, Symbol};
use ck_load::InstanceBinding;
use ck_lower::floor_ir::{self, ExprKind, Resolution};
use ck_resolve::{ProviderEntry, ProviderTable};
use ck_span::Span;

use crate::config::EnvConfig;
use crate::instances::ProviderInstances;

/// One interface-operation call, as either walk hands it to the decision.
///
/// A call is an operation and a span, and nothing about where it was written:
/// owner ruling #47 took the caller's position out of the decision entirely —
/// a stateful provider operation resolves its instance from the PROGRAM's text
/// (the placed Supervisor, the placed instance, the roster position), so a free
/// `fn` and a `receive` handler ask exactly the same question.
#[derive(Clone, Copy)]
pub(crate) struct OpCall {
    pub(crate) op: ck_hir::OpId,
    pub(crate) span: Span,
}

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
    instances: &ProviderInstances,
    config: &EnvConfig,
    interner: &Interner,
    lowered: &std::collections::HashSet<ck_hir::OpId>,
    mock_bindings: &std::collections::HashMap<ck_hir::OpId, FnId>,
) -> (OpDispatch, Vec<Diagnostic>) {
    let ops = bodies.iter().flat_map(|body| {
        body.iter().filter_map(|expr| match expr.kind {
            ExprKind::Ref(Resolution::Op(op)) => Some(OpCall {
                op,
                span: expr.span,
            }),
            _ => None,
        })
    });
    resolve_ops(
        ops,
        providers,
        instances,
        config,
        interner,
        lowered,
        mock_bindings,
    )
}

/// The operations whose provider `fn` is a bound TEMPLATE (`docs/05-control.md`),
/// each mapped to that template ([`decided_providers`], filtered). A template
/// never lowers as itself, so a call to one of these operations is stamped per
/// call, keyed exactly as a direct call to the template would be
/// (`compile::mono::stamp_key`), and the call lowers to its stamp.
pub(crate) fn template_providers(
    providers: (&ProviderTable, &ProviderInstances),
    config: &EnvConfig,
    interner: &Interner,
    lowered: &std::collections::HashSet<ck_hir::OpId>,
    is_template: &dyn Fn(FnId) -> bool,
) -> std::collections::HashMap<ck_hir::OpId, FnId> {
    decided_providers(providers, config, interner, lowered)
        .into_iter()
        .filter(|(_, f)| is_template(*f))
        .collect()
}

/// Every operation in the closure mapped to the provider `fn` the decision
/// below picks for it under `config`: the facts a call site needs before its
/// body lowers (which stamp it reaches, whether it may raise). The decision's
/// diagnostics are dropped here: the dispatch built over the lowered bodies
/// reports them at the call.
pub(crate) fn decided_providers(
    providers: (&ProviderTable, &ProviderInstances),
    config: &EnvConfig,
    interner: &Interner,
    lowered: &std::collections::HashSet<ck_hir::OpId>,
) -> std::collections::HashMap<ck_hir::OpId, FnId> {
    let no_mocks = std::collections::HashMap::new();
    let calls: Vec<OpCall> = interner
        .op_ids()
        .map(|op| OpCall {
            op,
            span: interner.op_data(op).span,
        })
        .collect();
    let (dispatch, _) = resolve_ops(
        calls.iter().copied(),
        providers.0,
        providers.1,
        config,
        interner,
        lowered,
        &no_mocks,
    );
    calls
        .iter()
        .filter_map(|c| dispatch.lookup(c.op).map(|f| (c.op, f)))
        .collect()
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
#[allow(clippy::too_many_arguments)] // Reason: the DI decision's inputs are irreducible — the calls, the provider table, the roster join, the config, the interner, and the two pre-empting sets (compiler-lowered ops, test mocks).
fn resolve_ops(
    ops: impl IntoIterator<Item = OpCall>,
    providers: &ProviderTable,
    instances: &ProviderInstances,
    config: &EnvConfig,
    interner: &Interner,
    lowered: &std::collections::HashSet<ck_hir::OpId>,
    mock_bindings: &std::collections::HashMap<ck_hir::OpId, FnId>,
) -> (OpDispatch, Vec<Diagnostic>) {
    let mut dispatch = OpDispatch::new();
    let mut diagnostics = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for call in ops {
        let (op_id, span) = (call.op, call.span);
        // A compiler-lowered operation (`Assert::*`, `Panic::raise`) carries no
        // provider by design — the compiler implements it — so it is never
        // provider-dispatched (`super::compile::maps::compiler_lowered_ops`).
        if lowered.contains(&op_id) {
            continue;
        }
        // Decided ONCE per op: the decision reads the program's roster and the
        // provider table, never the call's position (#47), so an op called from
        // ten places is one question and one diagnostic.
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
        let chosen = match candidates {
            [] => Err(no_provider(effect_name, op_name, span, interner)),
            [only] => match only.op(op_name) {
                Some(_) => Ok(only),
                None => Err(unimplemented_op(effect_name, op_name, only, span, interner)),
            },
            many => resolve_via_config(config, effect_name, op_name, many, span, interner),
        };
        let entry = match chosen {
            Ok(entry) => entry,
            Err(diag) => {
                diagnostics.push(diag);
                continue;
            }
        };
        // The STATEFUL provider gate (#37(b) / #42's mapping, re-cut by #47):
        // an operation served by an instance forwarder needs exactly one
        // registered instance to resolve to, and a placement to reach it by.
        if entry.needs_instance(op_name)
            && let Err(diag) =
                instance_gate((effect_name, op_name), entry, &call, instances, interner)
        {
            diagnostics.push(diag);
            continue;
        }
        if let Some(fn_id) = entry.op(op_name) {
            dispatch.insert(op_id, fn_id);
        }
    }

    (dispatch, diagnostics)
}

/// The refusals a STATEFUL actor-provider operation can hit, all four of them
/// at the CALL SITE because that is where the facts meet: what `instances`
/// declares, and whether the compiler could PLACE what it declared.
///
/// Each body hands the author the exact line to write (the #36 precedent — "a
/// refusal whose fix is one honest line should hand the author that line").
fn instance_gate(
    names: (&str, Symbol),
    entry: &ProviderEntry,
    call: &OpCall,
    instances: &ProviderInstances,
    interner: &Interner,
) -> Result<(), Diagnostic> {
    let (effect, op) = (names.0, interner.resolve(names.1));
    let provider = interner.resolve(entry.name);
    let Some(row) = instances.by_provider(provider) else {
        return Err(missing_instance(
            (effect, op, provider),
            &format!("{provider}::{provider}"),
            "declares no instance of it",
            call.span,
        ));
    };
    match row.binding {
        InstanceBinding::Bound(_) if instances.rooted() => Ok(()),
        InstanceBinding::Bound(_) => Err(unreachable_placement(
            (effect, op, provider),
            &row.path,
            call.span,
        )),
        InstanceBinding::Undeclared => Err(missing_instance(
            (effect, op, provider),
            &row.path,
            "declares no instance of it",
            call.span,
        )),
        InstanceBinding::Transient => Err(Diagnostic::error(
            "E0505",
            format!(
                "`{provider}` cannot service `{effect}::{op}`: `instances` declares \
                 one instance of `{path}`, but `{actor}` declares no `receive` \
                 slot, so it is TRANSIENT — it never registers and its region is \
                 freed at the end of its own `spawn`, leaving no state to \
                 provide from. Give `actor {actor}` a `receive` slot so the \
                 instance persists, or make the operation stateless (a handler \
                 that reaches no `let mut` binding is an ordinary module-level \
                 `fn` and needs no instance at all)",
                path = row.path,
                actor = row.actor,
            ),
            call.span,
        )),
        InstanceBinding::Many(n) => Err(Diagnostic::error(
            "E0504",
            format!(
                "`instances` declares {n} instances of `{path}`, so `{effect}::{op}` \
                 cannot resolve: one effect, one provider, ONE instance — a tie \
                 the config cannot break, because `config.{{env}}.ck` selects a \
                 PROVIDER and both candidates are the same one. Declare exactly \
                 one: `(| {path}, 1 |)` in `config`'s `instances`. (Instance \
                 fan-out waits for the round-robin multiplicity decision parked \
                 in docs/actors.md.)",
                path = row.path,
            ),
            call.span,
        )),
    }
}

/// **E0508** — a stateful operation whose provider PLACEMENT does not reach
/// this call (owner ruling #47's re-cut of #37(b), 2026-08-14).
///
/// # The one fact this code carries, restated (owner ruling #42, rider r1)
///
/// > A stateful provider operation reaches its instance through two compiler-
/// > placed addresses — the ROOT Supervisor's registry cell and the instance's
/// > own field in the program plex. E0508 is the refusal that says the program
/// > has a declared instance but no placement to reach it through.
///
/// It used to mean "wrong caller position" — a free `fn` had no receiver to
/// read `c.sup` out of, so the forwarder had no cell. #47 removed that
/// question: the Supervisor is an actor and nothing is special, so the boot
/// places it and every caller reaches the same constant. What survives is the
/// other half of the same sentence — a call whose provider was declared but
/// whose placement the compiler did not fold cannot resolve to an address, and
/// there is nothing left to fall back on. One code, one fact.
///
/// # Its retirement is named, not open-ended (owner ruling #47, rider 2)
///
/// This code exists because placement is still PARTIAL: the boot places the
/// root and the roster's registered rows, and nothing else. When sizes **S3**
/// places everything a program can start, every declared instance has a field
/// by construction, the condition above becomes unwritable, and **E0508
/// retires with its cell** — it must not linger as a zombie code guarding a
/// state the compiler can no longer be in.
fn unreachable_placement(names: (&str, &str, &str), path: &str, span: Span) -> Diagnostic {
    let (effect, op, provider) = names;
    Diagnostic::error(
        "E0508",
        format!(
            "`{provider}` cannot service `{effect}::{op}` here: its handler reaches \
             actor state, so the call resolves to a PLACED address — the declared \
             instance's field in the program plex, reached through the root \
             Supervisor's placed registry cell. `instances` declares \
             `(| {path}, 1 |)`, but this program's boot places no root, so there \
             is no cell to resolve through and no caller can supply one (an \
             instance's location is a compile-time fact, owner ruling #43 — never \
             a handle threaded through frames). Build this program through an \
             entry that boots its roster"
        ),
        span,
    )
}

/// **E0505** for a provider whose roster line is missing — the INSTANCE shape of
/// the one law [`config_selects_non_candidate`] states in full: the selected
/// provider cannot service this call, because no registered instance can hold
/// the state. The one refusal whose fix is literally one line of `instances`.
fn missing_instance(names: (&str, &str, &str), path: &str, what: &str, span: Span) -> Diagnostic {
    let (effect, op, provider) = names;
    Diagnostic::error(
        "E0505",
        format!(
            "`{provider}` cannot service `{effect}::{op}`: its handler reaches \
             actor state, so the call needs a declared INSTANCE to resolve to, \
             and `instances` {what}. Write the roster line: \
             `(| {path}, 1 |)` in `config`'s `instances` (owner ruling #31 \
             — a stateful provider is an ordinary actor in every clause, and \
             its instance count is declared like any other's)"
        ),
        span,
    )
}

/// The **check-path** half of DI: the same decision, diagnostics only.
///
/// `ckc check` does not lower, so it has no `OpDispatch` to keep — but the
/// resolution can still fail, and the author is entitled to hear it from the
/// command whose whole job is to say whether the program is well-formed.
pub(crate) fn dispatch_diagnostics(
    ops: impl IntoIterator<Item = OpCall>,
    providers: &ProviderTable,
    instances: &ProviderInstances,
    config: &EnvConfig,
    interner: &Interner,
    lowered: &std::collections::HashSet<ck_hir::OpId>,
) -> Vec<Diagnostic> {
    let no_mocks = std::collections::HashMap::new();
    resolve_ops(
        ops, providers, instances, config, interner, lowered, &no_mocks,
    )
    .1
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
fn resolve_via_config<'a>(
    config: &EnvConfig,
    effect: &str,
    op: Symbol,
    candidates: &'a [ProviderEntry],
    span: Span,
    interner: &Interner,
) -> Result<&'a ProviderEntry, Diagnostic> {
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
    if entry.op(op).is_none() {
        return Err(config_selects_non_candidate(
            effect, op, selected, candidates, span, interner,
        ));
    }
    Ok(entry)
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

/// Build **E0505** for the CONFIG shape of its one law.
///
/// **E0505 is: the selected provider cannot service this call.** That is the
/// whole code, stated once, and it now covers two ways a provider fails to
/// (owner ruling #42, VERIFIED 2026-08-13 — the widening is deliberate, and one
/// law gets one sentence):
///
/// - **the config shape**, here: the active environment's config selects a
///   provider for `effect` that is not among its candidates — the named
///   provider is unknown, or does not `provide` this effect (or this
///   operation). The binding cannot resolve the tie, so it is a clear config
///   error rather than a silent fallback;
/// - **the instance shape** ([`missing_instance`] and [`instance_gate`]'s
///   transient arm): the provider IS selected and DOES supply the operation,
///   but the operation is stateful and **no registered instance can hold the
///   state** — `instances` declares none, or declares one that is transient
///   (receive-less: never registered, region freed at the end of its own
///   `spawn`). A provider with no live state to provide from cannot service the
///   call any more than one that never implemented it.
///
/// The two-or-more direction is **E0504** in both shapes for the same reason:
/// an unbroken tie, whether between providers or between declared instances.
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
            receiver_ops: std::collections::HashSet::new(),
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
        assert_eq!(
            resolved.op(op),
            Some(FnId(2)),
            "config `Log <- FileLog` picks FileLog"
        );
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
