//! Slice C2 — the project-global provider table (the effect→provider binding,
//! resolve side).
//!
//! [`collect_project_providers`] walks every module in the build closure,
//! finds each provider module (`mod X provides E` — the `provides` clause on
//! the module header, slice-28 parser), resolves the provided effect `E` to its
//! [`EffectId`] through the [`ProjectEffectTable`] N2 built, and records — per
//! provider — the map from each of the effect's operation **names** to the
//! provider's implementing top-level `fn` (its [`FnId`], read from the linked
//! module scope). The result is a [`ProviderTable`]: `EffectId →
//! [ProviderEntry]`, the table the call-site resolution pass (**C4**) will
//! consult to bind an `Effect::op` reference to a concrete `fn`.
//!
//! This is the **provider analogue of the effect-uniqueness pass** ([`effects`]):
//! same [`ModuleSource`] iteration, same loader-agnostic stance (it consumes a
//! module set, never discovers files), same table-plus-diagnostics result
//! shape. It builds *only* the table. It deliberately does **not**:
//!
//! - **resolve which provider wins** at a call site — that is C4, and per
//!   `docs/effects.md#resolving-an-effect-to-a-provider` resolution must never
//!   silently pick among several; this pass records *all* providers of an
//!   effect, the multi-impl tie-break is C4's (config) concern;
//! - **check signature coherence** of a provider `fn` against the effect's op
//!   contract — deferred to a later "make it awesome" slice. The match is by op
//!   **name** only; whether the shapes agree is nobody's job yet.
//!
//! Two diagnostics are its own:
//!
//! - **E0502** — a `provides` clause naming an effect no `effect` declaration
//!   in the closure defines. Without it the table cannot be built (there is no
//!   [`EffectId`] to key the provider under), so detecting it is intrinsic.
//! - **E0507** — a provider supplying no `fn` for one or more of the effect's
//!   operations, reported AT THE CLAUSE. The table still records only the ops
//!   it found (a partial provider stays usable for those); the diagnostic is
//!   the provider-side half of what the call site reports as E0503, and it is
//!   the half that names the fix's location.
//!
//! An ACTOR provider supplies an operation two ways, both ending in a
//! module-scope `fn`: a handler reaching no state IS one, and a handler
//! reaching state is reached through the forwarder the §2a desugar emitted for
//! it. The second is recorded on [`ProviderEntry::receiver_ops`], because that
//! call needs an instance and therefore a receiver at the call site.

use std::collections::HashMap;

use ck_diag::Diagnostic;
use ck_hir::{EffectId, FnId, Interner, ItemRef, ModuleId, Symbol};
use ck_span::Span;
use ck_syntax::ModuleHeader;

use crate::child_nodes;
use crate::effects::{ModuleSource, ProjectEffectTable};
use crate::link::LinkedProject;

/// One provider of an effect: the provider module's handle and name, plus the
/// map from each implemented operation **name** to the top-level `fn` that
/// implements it. A provider missing one of the effect's operations simply has
/// no entry for that name — signature coherence (every op present, shapes
/// matching) is a deferred check, not enforced here.
#[derive(Debug, Clone)]
pub struct ProviderEntry {
    /// The provider module's [`ModuleId`] (`mod StdoutLog …` → `StdoutLog`).
    pub module: ModuleId,
    /// The provider module's name, interned. Project-globally unique (every
    /// module name is — E0602), so it identifies the provider.
    pub name: Symbol,
    /// Operation name → implementing top-level `fn`. Keyed by the effect's op
    /// name (`info`), valued by the provider `fn`'s [`FnId`].
    pub ops: HashMap<Symbol, FnId>,
    /// Which of [`ops`](Self::ops) are served by a generated FORWARDER rather
    /// than by a like-named `fn` — the state-reaching handlers of an ACTOR
    /// provider (`ck_load::desugar::forward`, owner ruling #37(b)).
    ///
    /// The call site has to know: a forwarder resolves the provider INSTANCE,
    /// so it takes the caller's own receiver as a leading argument, and a
    /// caller that has none cannot make the call at all (**E0508**). Recorded
    /// here because this is where "which fn services this op" is decided; the
    /// alternative is the call site re-deriving it from the desugar's tables,
    /// which is two places that must agree about one fact.
    pub receiver_ops: std::collections::HashSet<Symbol>,
}

impl ProviderEntry {
    /// The [`FnId`] this provider implements operation `name` with, if it
    /// implements it at all.
    #[must_use]
    pub fn op(&self, name: Symbol) -> Option<FnId> {
        self.ops.get(&name).copied()
    }

    /// Whether operation `name` is served by an instance FORWARDER — the
    /// stateful actor-provider case, which needs a receiver at the call site.
    #[must_use]
    pub fn needs_instance(&self, name: Symbol) -> bool {
        self.receiver_ops.contains(&name)
    }
}

/// The project-global provider table: every effect mapped to the providers that
/// `provide` it (in module-source order). Built once per build by
/// [`collect_project_providers`]; C4 will reach it to resolve an `Effect::op`
/// reference to a concrete provider `fn` — the provider analogue of the
/// [`ProjectEffectTable`](crate::ProjectEffectTable).
#[derive(Debug, Default)]
pub struct ProviderTable {
    by_effect: HashMap<EffectId, Vec<ProviderEntry>>,
}

impl ProviderTable {
    /// The providers of `effect`, in the order their modules were walked. Empty
    /// for an effect no module provides (most effects, until a provider lands),
    /// or for an unknown handle.
    #[must_use]
    pub fn providers(&self, effect: EffectId) -> &[ProviderEntry] {
        self.by_effect.get(&effect).map_or(&[], Vec::as_slice)
    }

    /// Every `(effect, providers)` row, for a caller that needs the whole
    /// table rather than one effect's — the driver's forwarder-op scan
    /// (`ck_driver::compile::maps::cell_ops`).
    pub fn iter(&self) -> impl Iterator<Item = (EffectId, &[ProviderEntry])> {
        self.by_effect.iter().map(|(&e, v)| (e, v.as_slice()))
    }

    /// Number of distinct effects that have at least one provider.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_effect.len()
    }

    /// Whether the closure declared no providers.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_effect.is_empty()
    }
}

/// The result of the provider-table pass: the table plus every E0502 raised
/// while building it.
#[derive(Debug)]
pub struct ProjectProviders {
    pub table: ProviderTable,
    pub diagnostics: Vec<Diagnostic>,
}

/// The empty forwarder list a MODULE-form `provides` carries: a module has no
/// state and therefore no state-reaching handler to forward to.
const NO_FORWARDERS: &[(String, String)] = &[];

/// One `actor X provides E` head, as the §2a desugar recorded it.
///
/// Carried as plain data rather than read off the tree because by this point
/// there is no tree to read it from: the desugar has already replaced the
/// `actor` block with its record + impls. Plain `String`s and a [`Span`] keep
/// `ck_resolve` free of any dependency on `ck_load`.
#[derive(Debug, Clone)]
pub struct ActorProviderRow {
    /// The provided effect's name, as written in the clause.
    pub effect: String,
    /// The anchor a provider-table diagnostic reports at, in DESUGARED
    /// coordinates (the generated `record <actor>` name token).
    pub span: Span,
    /// `(operation name, forwarder fn name)` per state-reaching handler the
    /// desugar emitted a forwarder for — what makes a stateful handler an
    /// operation rather than an invisible trait method.
    pub receiver_ops: Vec<(String, String)>,
}

/// One page handed to the provider-table pass: its module source, plus the
/// **actor-borne** `provides` clauses the §2a desugar recorded for it.
///
/// CkLang has two provider forms and they bind identically — the provider is
/// the MODULE and its operations are the module-scope `fn`s. They differ only
/// in what carries the clause: a `mod X provides E` header, or an
/// `actor X provides E { … }` head. The actor form exists because a provider
/// that needs its own state cannot be a module (a module-level `let mut` is a
/// parse error, and an actor's `let mut` bindings ARE its state) —
/// `docs/effects.md` · "Module providers vs actor providers".
///
/// The actor rows arrive as data rather than being read off the tree because
/// by this point there is no tree to read them from: the desugar has already
/// replaced the `actor` block with its record + impls, and the clause survives
/// only in the side-table it recorded (`ck_load::desugar::ActorProvides`) —
/// the same channel `actor_names` and `mailboxes` travel on. Carried as plain
/// `(name, span)` pairs so `ck_resolve` keeps no dependency on `ck_load`.
#[derive(Clone, Copy)]
pub struct ProviderSource<'a> {
    /// The page's desugared tree and text.
    pub module: ModuleSource<'a>,
    /// One [`ActorProviderRow`] per `actor … provides …` on this page.
    pub actor_provides: &'a [ActorProviderRow],
}

/// Run the project-global provider-table pass over `pages` (the whole build
/// closure), against the already-built effect table (`effects`, N2) and linked
/// module table (`linked`, L3–L5).
///
/// For each `mod X provides E` **and** each `actor Y provides E` in the
/// closure: resolve `E` to its [`EffectId`] (an unknown effect is **E0502**,
/// skipped), then record a [`ProviderEntry`] mapping each of `E`'s operation
/// names to the like-named top-level `fn` in the page's module scope. Returns
/// the table and any E0502s.
///
/// **Which of an actor's fns are operations.** The receiver analysis splits an
/// actor's helpers: one reaching no actor state is emitted as a plain
/// module-level `fn` and is found here like any provider fn; one reaching state
/// becomes a `<Actor>Ops` trait method with a trailing receiver and is NOT a
/// module item — so it is bound through the FORWARDER the desugar emitted for
/// it ([`ActorProviderRow::receiver_ops`]), and recorded as instance-needing so
/// the call site knows it must supply a receiver (owner ruling #37(b)).
#[must_use]
pub fn collect_project_providers<'a>(
    pages: impl IntoIterator<Item = ProviderSource<'a>>,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> ProjectProviders {
    let mut table = ProviderTable::default();
    let mut diagnostics = Vec::new();

    for page in pages {
        let module = page.module;
        // A source file carries exactly one `mod Name` header, and it names the
        // provider for BOTH forms (an actor provider's ops are its page's
        // module-scope fns), so the header is read once and reused.
        let Some(header) = child_nodes(module.tree).find_map(ModuleHeader::from_node) else {
            continue;
        };
        // A header missing its own `mod Name` was already diagnosed by the
        // parser; without it there is no provider to bind, so skip.
        let Some(name_tok) = header.name() else {
            continue;
        };
        let provider_sym = interner.intern(name_tok.text(module.src));

        // The module form, then every actor form on the page — one binding
        // path, fed by two syntaxes.
        let module_form = header
            .provides()
            .map(|tok| (tok.text(module.src), tok.span, NO_FORWARDERS));
        let actor_forms = page
            .actor_provides
            .iter()
            .map(|row| (row.effect.as_str(), row.span, row.receiver_ops.as_slice()));
        for (effect_text, span, forwarders) in module_form.into_iter().chain(actor_forms) {
            let effect_sym = interner.intern(effect_text);
            let Some(effect) = effects.effect(effect_sym) else {
                diagnostics.push(unknown_effect(effect_sym, provider_sym, span, interner));
                continue;
            };
            if let Some(entry) =
                build_provider_entry(provider_sym, effect, forwarders, linked, effects, interner)
            {
                if let Some(diag) = unsupplied_ops(&entry, effect, span, effects, interner) {
                    diagnostics.push(diag);
                }
                table.by_effect.entry(effect).or_default().push(entry);
            }
        }
    }

    ProjectProviders { table, diagnostics }
}

/// Build the [`ProviderEntry`] for provider module `provider` of `effect`:
/// look its module up in the linked table, then match each of `effect`'s
/// operation **names** to a like-named top-level `fn` in the provider's merged
/// scope. Returns `None` if the provider module is not in the linked table (it
/// was filtered out before linking) — the table simply gains no entry. An op
/// the provider does not implement (no matching `fn`) is omitted from `ops`,
/// not an error (signature coherence is a deferred check).
fn build_provider_entry(
    provider: Symbol,
    effect: EffectId,
    forwarders: &[(String, String)],
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> Option<ProviderEntry> {
    let module = linked.modules.module(provider)?;
    let scope = linked.modules.scope(module)?;
    let lookup = |name: Symbol| match scope.lookup(name).map(|e| e.item) {
        Some(ItemRef::Fn(fn_id)) => Some(fn_id),
        _ => None,
    };
    let mut ops = HashMap::new();
    let mut receiver_ops = std::collections::HashSet::new();
    for &op_id in effects.operations(effect) {
        let op_name = interner.op_data(op_id).name;
        // The like-named module-scope `fn` first: that is how BOTH provider
        // forms supply a stateless operation, and it is the whole binding for
        // a `mod X provides E`.
        if let Some(fn_id) = lookup(op_name) {
            ops.insert(op_name, fn_id);
            continue;
        }
        // Otherwise a state-reaching handler of an ACTOR provider, reached
        // through the forwarder the desugar emitted for it. The op is bound to
        // that fn and recorded as instance-needing, which is what turns the
        // former E0507 into a dispatchable call (owner ruling #37(b)).
        let written = interner.resolve(op_name).to_owned();
        let Some((_, forwarder)) = forwarders.iter().find(|(op, _)| *op == written) else {
            continue;
        };
        let forwarder_sym = interner.intern(forwarder);
        if let Some(fn_id) = lookup(forwarder_sym) {
            ops.insert(op_name, fn_id);
            receiver_ops.insert(op_name);
        }
    }
    Some(ProviderEntry {
        module,
        name: provider,
        ops,
        receiver_ops,
    })
}

/// Build **E0507**: a `provides` clause whose provider supplies no `fn` for one
/// or more of the effect's operations — reported at the CLAUSE, which is where
/// the claim was made, rather than at whatever call site later fails to
/// resolve (that one is E0503's).
///
/// **What changed with the provider call surface** (owner ruling #37(b)): this
/// used to distinguish an operation that was never written from one that IS
/// written but reaches actor state, because the second was true and had no fix
/// — "a stateful handler is not dispatchable yet". It is dispatchable now: the
/// desugar emits a forwarder for it and [`build_provider_entry`] binds the
/// operation to that forwarder, so a state-reaching handler no longer reaches
/// here at all. The sentence is deleted rather than reworded, because a
/// diagnostic that explains a wall which no longer exists is worse than none:
/// what is left is the one honest case, an operation the provider does not
/// supply. Anything the desugar could not forward (a parameter list it cannot
/// read by name — `ck_load::desugar::params`) lands here too, as exactly what
/// it is: an operation with no `fn`.
fn unsupplied_ops(
    entry: &ProviderEntry,
    effect: EffectId,
    span: Span,
    effects: &ProjectEffectTable,
    interner: &Interner,
) -> Option<Diagnostic> {
    let absent: Vec<String> = effects
        .operations(effect)
        .iter()
        .map(|&op_id| interner.op_data(op_id).name)
        .filter(|&name| entry.op(name).is_none())
        .map(|name| interner.resolve(name).to_owned())
        .collect();
    if absent.is_empty() {
        return None;
    }
    let provider = interner.resolve(entry.name);
    let effect_name = interner.resolve(interner.effect_data(effect).name);
    Some(Diagnostic::error(
        "E0507",
        format!(
            "`{provider}` provides effect `{effect_name}` but supplies no `fn` for {} \u{2014} \
             write it as a top-level `fn` in `{provider}` (an `actor` provider may \
             also write it as a handler that reaches its state: the desugar \
             forwards to it)",
            quoted(&absent)
        ),
        span,
    ))
}

/// `a`, `b` and `c` — the op-name list E0507 reads out.
fn quoted(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    match quoted.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, head)) => format!("{} and {last}", head.join(", ")),
    }
}

/// Build the **E0502** diagnostic: a `mod X provides E` whose `E` names no
/// effect declared anywhere in the build closure. Primary on the effect
/// reference in the `provides` clause; the self-contained message names both
/// the provider and the remedy (declare the effect, or correct the name) since
/// there is no second source location to label.
fn unknown_effect(effect: Symbol, provider: Symbol, span: Span, interner: &Interner) -> Diagnostic {
    let effect = interner.resolve(effect).to_owned();
    let provider = interner.resolve(provider);
    Diagnostic::error(
        "E0502",
        format!(
            "`{provider}` provides unknown effect `{effect}` — \
             declare `effect {effect}`, or correct the name to a declared effect"
        ),
        span,
    )
}

#[cfg(test)]
#[path = "provider/tests.rs"]
mod tests;
