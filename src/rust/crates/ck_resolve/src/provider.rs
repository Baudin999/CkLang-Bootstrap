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

use std::collections::HashMap;
use std::fmt::Write as _;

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

/// The empty stateful-handler list a MODULE-form `provides` carries: a module
/// has no handlers at all, so nothing of its can be "declared but stateful".
const NO_HANDLERS: &[String] = &[];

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
    /// `(provided effect name, anchor span, stateful handler names)` per
    /// `actor … provides …` on this page. The span is in DESUGARED coordinates
    /// — see `ActorProvides`. The handler names are what let **E0507** explain
    /// a missing operation the author can plainly see they wrote.
    pub actor_provides: &'a [(String, Span, Vec<String>)],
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
/// module item, so it is not found. A stateful handler is therefore bound by
/// neither form today — the honest boundary, pinned by the capability matrix.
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
            .map(|tok| (tok.text(module.src), tok.span, NO_HANDLERS));
        let actor_forms = page
            .actor_provides
            .iter()
            .map(|(name, span, stateful)| (name.as_str(), *span, stateful.as_slice()));
        for (effect_text, span, stateful) in module_form.into_iter().chain(actor_forms) {
            let effect_sym = interner.intern(effect_text);
            let Some(effect) = effects.effect(effect_sym) else {
                diagnostics.push(unknown_effect(effect_sym, provider_sym, span, interner));
                continue;
            };
            if let Some(entry) =
                build_provider_entry(provider_sym, effect, linked, effects, interner)
            {
                if let Some(diag) =
                    unsupplied_ops(&entry, effect, stateful, span, effects, interner)
                {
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

/// Build **E0507**: a `provides` clause whose provider supplies no `fn` for one
/// or more of the effect's operations — reported at the CLAUSE, which is where
/// the claim was made, rather than at whatever call site later fails to
/// resolve (that one is E0503's).
///
/// The message distinguishes the two ways an operation goes missing, because
/// the fixes are nothing alike:
///
/// - **not written** — the ordinary case. Write the `fn`.
/// - **written, but it reaches actor state** — the actor-provider case. The
///   author can see `fn add` on the page; telling them to write it would be
///   false. The §2a desugar emitted it as a `<Actor>Ops` trait method with a
///   trailing receiver, so it is not a module-scope operation, and there is
///   nothing to fix in the source: dispatching a stateful handler needs an
///   addressable provider instance, which the actor substrate does not offer
///   yet. Saying so is the whole reason `stateful_handlers` is recorded.
fn unsupplied_ops(
    entry: &ProviderEntry,
    effect: EffectId,
    stateful: &[String],
    span: Span,
    effects: &ProjectEffectTable,
    interner: &Interner,
) -> Option<Diagnostic> {
    let mut written = Vec::new();
    let mut absent = Vec::new();
    for &op_id in effects.operations(effect) {
        let name = interner.op_data(op_id).name;
        if entry.op(name).is_some() {
            continue;
        }
        let name = interner.resolve(name).to_owned();
        if stateful.contains(&name) {
            written.push(name);
        } else {
            absent.push(name);
        }
    }
    if written.is_empty() && absent.is_empty() {
        return None;
    }
    let provider = interner.resolve(entry.name);
    let effect_name = interner.resolve(interner.effect_data(effect).name);
    let mut msg = format!("`{provider}` provides effect `{effect_name}` but supplies no ");
    if !absent.is_empty() {
        let _ = write!(msg, "`fn` for {}", quoted(&absent));
        if !written.is_empty() {
            msg.push_str("; and ");
        }
    }
    if !written.is_empty() {
        let _ = write!(
            msg,
            "operation for {} — declared here, but reaching actor state, so the \
             actor desugar emits each as a `{provider}Ops` method taking the \
             receiver rather than as a module-level `fn`. A stateful handler is \
             not dispatchable yet: an operation call has no provider instance to \
             pass it. Nothing in this file is written wrong",
            quoted(&written)
        );
    }
    Some(Diagnostic::error("E0507", msg, span))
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
mod tests {
    use super::*;
    use crate::{FileRole, ModuleFile, collect_project_effects, link_project};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;
    use ck_syntax::SyntaxNode;

    /// A page carrying **no** actor-borne `provides` rows — the shape every
    /// test that exercises only the `mod X provides E` form wants. The actor
    /// form is fed its rows explicitly (see
    /// `an_actor_provides_row_binds_the_page_module`).
    fn page(module: ModuleSource<'_>) -> ProviderSource<'_> {
        ProviderSource {
            module,
            actor_provides: &[],
        }
    }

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
                page(ModuleSource {
                    tree: &log,
                    src: LOG_SRC,
                }),
                page(ModuleSource {
                    tree: &stdout,
                    src: STDOUT_SRC,
                }),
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
            [page(ModuleSource { tree: &tree, src })],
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
            [page(ModuleSource { tree: &tree, src })],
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
                page(ModuleSource {
                    tree: &log,
                    src: LOG_SRC,
                }),
                page(ModuleSource {
                    tree: &stdout,
                    src: partial,
                }),
            ],
            &linked,
            &effects.table,
            &mut interner,
        );

        // MOVED (DI-at-check): the missing op is now **E0507**, reported at the
        // `provides` clause. What did NOT change is the TABLE — it still records
        // exactly the ops it found, so a partial provider is still usable for
        // the ops it does implement, and only the call to the missing one fails
        // (E0503). Diagnosing and registering are separate, and this test pins
        // both halves precisely because it used to pin "never an error here".
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0507");
        assert!(
            out.diagnostics[0].message.contains("`warn`"),
            "E0507 names the missing op: {}",
            out.diagnostics[0].message,
        );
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
    /// The ACTOR provider form binds through the SAME path the module form
    /// does: the provider is the page's module, its ops are the module-scope
    /// `fn`s, and the only difference is where the clause came from.
    ///
    /// The row is supplied directly here because by this stage the `actor`
    /// block is gone — the §2a desugar has already rewritten the page and
    /// recorded the clause on its side-table, so the tree this pass sees is
    /// exactly the ordinary CkLang the test writes.
    #[test]
    fn an_actor_provides_row_binds_the_page_module() {
        let log_src = "mod Log\n\neffect Log {\n  fn info(msg: String) -> Unit\n}\n";
        // The desugar's output shape for `actor Sink provides Log { fn info(…) }`
        // with a receiver-FREE handler: a record plus a module-scope fn.
        let sink_src =
            "mod Sink\n\nrecord Sink {\n  id: ActorId,\n}\n\nfn info(msg: String) -> Unit { }\n";
        let log = tree_of(0, log_src);
        let sink = tree_of(1, sink_src);
        let mut interner = Interner::new();
        let effects = collect_project_effects(
            [
                ModuleSource {
                    tree: &log,
                    src: log_src,
                },
                ModuleSource {
                    tree: &sink,
                    src: sink_src,
                },
            ],
            &mut interner,
        );
        let linked = link_project(
            [
                ModuleFile {
                    tree: &log,
                    src: log_src,
                    role: FileRole::Impl,
                },
                ModuleFile {
                    tree: &sink,
                    src: sink_src,
                    role: FileRole::Impl,
                },
            ],
            &mut interner,
        );
        let rows = [(
            "Log".to_owned(),
            ck_span::Span::new(FileId(1), ck_span::BytePos(0), ck_span::BytePos(0)),
            Vec::new(),
        )];
        let out = collect_project_providers(
            [
                page(ModuleSource {
                    tree: &log,
                    src: log_src,
                }),
                ProviderSource {
                    module: ModuleSource {
                        tree: &sink,
                        src: sink_src,
                    },
                    actor_provides: &rows,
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
        assert_eq!(providers.len(), 1, "the actor page is the one provider");
        assert_eq!(providers[0].name, interner.intern("Sink"));
        assert!(
            providers[0].op(interner.intern("info")).is_some(),
            "a receiver-free actor handler IS a module-scope op",
        );
    }

    /// An actor row naming an effect nothing declares is the same **E0502** the
    /// module form raises — one code, one law, two syntaxes.
    #[test]
    fn an_actor_provides_row_with_an_unknown_effect_is_e0502() {
        let src = "mod Sink\n\nrecord Sink {\n  id: ActorId,\n}\n";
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
        let rows = [(
            "Nope".to_owned(),
            ck_span::Span::new(FileId(0), ck_span::BytePos(0), ck_span::BytePos(4)),
            Vec::new(),
        )];
        let out = collect_project_providers(
            [ProviderSource {
                module: ModuleSource { tree: &tree, src },
                actor_provides: &rows,
            }],
            &linked,
            &effects.table,
            &mut interner,
        );

        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0502");
    }
}
