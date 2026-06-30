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
//!   contract — deferred to a later "make it awesome" slice. At C2 the match is
//!   by op **name** only: a provider missing an op simply does not record that
//!   op (its `ops` map omits the name), never an error here.
//!
//! The one diagnostic it owns is **E0502**: a `provides` clause naming an
//! effect that no `effect` declaration in the closure defines — without that
//! the table cannot be built (there is no [`EffectId`] to key the provider
//! under), so detecting it is intrinsic to the pass.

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
}

impl ProviderEntry {
    /// The [`FnId`] this provider implements operation `name` with, if it
    /// implements it at all.
    #[must_use]
    pub fn op(&self, name: Symbol) -> Option<FnId> {
        self.ops.get(&name).copied()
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

/// Run the project-global provider-table pass over `modules` (the whole build
/// closure), against the already-built effect table (`effects`, N2) and linked
/// module table (`linked`, L3–L5).
///
/// For each `mod X provides E` in the closure: resolve `E` to its [`EffectId`]
/// (an unknown effect is **E0502**, skipped), then record a [`ProviderEntry`]
/// mapping each of `E`'s operation names to the like-named top-level `fn` in
/// `X`'s linked scope. Returns the table and any E0502s.
#[must_use]
pub fn collect_project_providers<'a>(
    modules: impl IntoIterator<Item = ModuleSource<'a>>,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> ProjectProviders {
    let mut table = ProviderTable::default();
    let mut diagnostics = Vec::new();

    for module in modules {
        // A source file carries exactly one `mod Name` header; once found and
        // processed, stop scanning that file's top level.
        for node in child_nodes(module.tree) {
            let Some(header) = ModuleHeader::from_node(node) else {
                continue;
            };
            // A regular (non-provider) module has no `provides` clause.
            let Some(effect_tok) = header.provides() else {
                break;
            };
            // A header missing its own `mod Name` was already diagnosed by the
            // parser; without it there is no provider to bind, so skip.
            let Some(name_tok) = header.name() else {
                break;
            };
            let effect_sym = interner.intern(effect_tok.text(module.src));
            let provider_sym = interner.intern(name_tok.text(module.src));

            let Some(effect) = effects.effect(effect_sym) else {
                diagnostics.push(unknown_effect(
                    effect_sym,
                    provider_sym,
                    effect_tok.span,
                    interner,
                ));
                break;
            };

            if let Some(entry) =
                build_provider_entry(provider_sym, effect, linked, effects, interner)
            {
                table.by_effect.entry(effect).or_default().push(entry);
            }
            break;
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
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    interner: &Interner,
) -> Option<ProviderEntry> {
    let module = linked.modules.module(provider)?;
    let scope = linked.modules.scope(module)?;
    let mut ops = HashMap::new();
    for &op_id in effects.operations(effect) {
        let op_name = interner.op_data(op_id).name;
        if let Some(entry) = scope.lookup(op_name)
            && let ItemRef::Fn(fn_id) = entry.item
        {
            ops.insert(op_name, fn_id);
        }
    }
    Some(ProviderEntry {
        module,
        name: provider,
        ops,
    })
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
            "module `{provider}` provides unknown effect `{effect}` — \
             declare `effect {effect}`, or correct the name to a declared effect"
        ),
        span,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FileRole, ModuleFile, collect_project_effects, link_project};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;
    use ck_syntax::SyntaxNode;

    /// Parse one module's source into a tree on `file`.
    fn tree_of(file: u32, src: &str) -> SyntaxNode {
        parse(FileId(file), lex(FileId(file), src)).tree
    }

    /// The closure used by most tests: an `effect Log` module and a
    /// `mod StdoutLog provides Log` provider with the six log ops as stub fns.
    /// Mirrors the real stdlib `Log` / `StdoutLog` pair the corpus loads.
    const LOG_SRC: &str = "mod Log\n\n\
        effect Log {\n  fn info(msg: String) -> Unit\n  fn warn(msg: String) -> Unit\n}\n";
    const STDOUT_SRC: &str = "mod StdoutLog provides Log\n\n\
        fn info(msg: String) -> Unit {}\n  fn warn(msg: String) -> Unit {}\n";

    #[test]
    fn provider_binds_to_its_effect_with_op_fn_ids() {
        let log = tree_of(0, LOG_SRC);
        let stdout = tree_of(1, STDOUT_SRC);
        let mut interner = Interner::new();

        let effects = collect_project_effects(
            [
                ModuleSource {
                    tree: &log,
                    src: LOG_SRC,
                },
                ModuleSource {
                    tree: &stdout,
                    src: STDOUT_SRC,
                },
            ],
            &mut interner,
        );
        let linked = link_project(
            [
                ModuleFile {
                    tree: &log,
                    src: LOG_SRC,
                    role: FileRole::Impl,
                },
                ModuleFile {
                    tree: &stdout,
                    src: STDOUT_SRC,
                    role: FileRole::Impl,
                },
            ],
            &mut interner,
        );
        let out = collect_project_providers(
            [
                ModuleSource {
                    tree: &log,
                    src: LOG_SRC,
                },
                ModuleSource {
                    tree: &stdout,
                    src: STDOUT_SRC,
                },
            ],
            &linked,
            &effects.table,
            &mut interner,
        );

        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let log_eid = effects
            .table
            .effect(interner.intern("Log"))
            .expect("Log effect");
        let providers = out.table.providers(log_eid);
        assert_eq!(providers.len(), 1, "exactly StdoutLog provides Log");
        let entry = &providers[0];
        assert_eq!(entry.name, interner.intern("StdoutLog"));

        // `info` points at StdoutLog's own top-level `info` fn.
        let info_sym = interner.intern("info");
        let info_fn = entry.op(info_sym).expect("StdoutLog implements info");
        let stdout_mid = linked
            .modules
            .module(interner.intern("StdoutLog"))
            .expect("StdoutLog module");
        let stdout_scope = linked.modules.scope(stdout_mid).expect("scope");
        let ItemRef::Fn(expected) = stdout_scope.lookup(info_sym).expect("info fn").item else {
            panic!("StdoutLog::info should be a fn");
        };
        assert_eq!(info_fn, expected, "op `info` → StdoutLog's `info` FnId");
        // Both ops mapped.
        assert!(entry.op(interner.intern("warn")).is_some());
        assert_eq!(entry.ops.len(), 2);
    }

    #[test]
    fn provides_unknown_effect_fires_e0502() {
        // A provider naming an effect no module declares.
        let src = "mod Rogue provides UnknownEffect\n\nfn op() -> Unit {}\n";
        let tree = tree_of(0, src);
        let mut interner = Interner::new();

        let effects = collect_project_effects([ModuleSource { tree: &tree, src }], &mut interner);
        let linked = link_project(
            [ModuleFile {
                tree: &tree,
                src,
                role: FileRole::Impl,
            }],
            &mut interner,
        );
        let out = collect_project_providers(
            [ModuleSource { tree: &tree, src }],
            &linked,
            &effects.table,
            &mut interner,
        );

        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0502");
        assert!(out.table.is_empty(), "no effect bound for an unknown name");
    }

    #[test]
    fn regular_module_without_provides_is_not_a_provider() {
        let src = "mod Plain\n\nfn helper() -> Unit {}\n";
        let tree = tree_of(0, src);
        let mut interner = Interner::new();

        let effects = collect_project_effects([ModuleSource { tree: &tree, src }], &mut interner);
        let linked = link_project(
            [ModuleFile {
                tree: &tree,
                src,
                role: FileRole::Impl,
            }],
            &mut interner,
        );
        let out = collect_project_providers(
            [ModuleSource { tree: &tree, src }],
            &linked,
            &effects.table,
            &mut interner,
        );

        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert!(
            out.table.is_empty(),
            "a `mod` with no `provides` adds nothing"
        );
    }

    #[test]
    fn provider_missing_an_op_records_only_the_ops_it_implements() {
        // StdoutLog implements only `info`, not `warn` — `warn` is omitted from
        // the entry's op map (signature coherence is a deferred check).
        let partial = "mod StdoutLog provides Log\n\nfn info(msg: String) -> Unit {}\n";
        let log = tree_of(0, LOG_SRC);
        let stdout = tree_of(1, partial);
        let mut interner = Interner::new();

        let effects = collect_project_effects(
            [
                ModuleSource {
                    tree: &log,
                    src: LOG_SRC,
                },
                ModuleSource {
                    tree: &stdout,
                    src: partial,
                },
            ],
            &mut interner,
        );
        let linked = link_project(
            [
                ModuleFile {
                    tree: &log,
                    src: LOG_SRC,
                    role: FileRole::Impl,
                },
                ModuleFile {
                    tree: &stdout,
                    src: partial,
                    role: FileRole::Impl,
                },
            ],
            &mut interner,
        );
        let out = collect_project_providers(
            [
                ModuleSource {
                    tree: &log,
                    src: LOG_SRC,
                },
                ModuleSource {
                    tree: &stdout,
                    src: partial,
                },
            ],
            &linked,
            &effects.table,
            &mut interner,
        );

        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let log_eid = effects
            .table
            .effect(interner.intern("Log"))
            .expect("Log effect");
        let entry = &out.table.providers(log_eid)[0];
        assert!(entry.op(interner.intern("info")).is_some());
        assert!(
            entry.op(interner.intern("warn")).is_none(),
            "an unimplemented op is omitted, not an error"
        );
        assert_eq!(entry.ops.len(), 1);
    }
}
