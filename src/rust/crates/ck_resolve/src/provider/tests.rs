//! The provider-table pass's unit tests (`super`), split out of `provider.rs`
//! for the R3 file-LoC cap when the forwarder binding (owner ruling #37(b))
//! added its two rows.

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
    let rows = [ActorProviderRow {
        effect: "Log".to_owned(),
        span: ck_span::Span::new(FileId(1), ck_span::BytePos(0), ck_span::BytePos(0)),
        receiver_ops: Vec::new(),
    }];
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

/// A STATE-REACHING handler binds through its FORWARDER (owner ruling
/// #37(b)): the desugar emits `ck_op_bump` beside the `CounterOps::bump`
/// method, the row names the pair, and the operation is registered against
/// the forwarder — recorded as instance-needing, because that call needs a
/// receiver at its site. Before this, the op was bound by nobody and the
/// clause reported E0507 for an operation the author could see on the page.
#[test]
fn a_receiver_backed_operation_binds_to_its_forwarder() {
    let tally_src = "mod Tally\n\neffect Tally {\n  fn bump(n: Int) -> Unit\n}\n";
    // The desugar's output shape for a state-reaching `fn bump`: the trait
    // method is not a module item, the forwarder is.
    let counter_src = "mod Counter\n\nrecord Counter {\n  id: ActorId,\n}\n\n\
         fn ck_op_bump(host: usize, n: Int) -> Unit { }\n";
    let tally = tree_of(0, tally_src);
    let counter = tree_of(1, counter_src);
    let mut interner = Interner::new();
    let effects = collect_project_effects(
        [
            ModuleSource {
                tree: &tally,
                src: tally_src,
            },
            ModuleSource {
                tree: &counter,
                src: counter_src,
            },
        ],
        &mut interner,
    );
    let linked = link_project(
        [
            ModuleFile {
                tree: &tally,
                src: tally_src,
                role: FileRole::Impl,
            },
            ModuleFile {
                tree: &counter,
                src: counter_src,
                role: FileRole::Impl,
            },
        ],
        &mut interner,
    );
    let rows = [ActorProviderRow {
        effect: "Tally".to_owned(),
        span: ck_span::Span::new(FileId(1), ck_span::BytePos(0), ck_span::BytePos(0)),
        receiver_ops: vec![("bump".to_owned(), "ck_op_bump".to_owned())],
    }];
    let out = collect_project_providers(
        [
            page(ModuleSource {
                tree: &tally,
                src: tally_src,
            }),
            ProviderSource {
                module: ModuleSource {
                    tree: &counter,
                    src: counter_src,
                },
                actor_provides: &rows,
            },
        ],
        &linked,
        &effects.table,
        &mut interner,
    );

    assert!(
        out.diagnostics.is_empty(),
        "E0507 must stop firing for a forwarded handler: {:?}",
        out.diagnostics
    );
    let eid = effects
        .table
        .effect(interner.intern("Tally"))
        .expect("Tally effect");
    let entry = &out.table.providers(eid)[0];
    let bump = interner.intern("bump");
    let forwarder = interner.intern("ck_op_bump");
    let scope = linked
        .modules
        .module(interner.intern("Counter"))
        .and_then(|m| linked.modules.scope(m))
        .expect("Counter scope");
    let ItemRef::Fn(expected) = scope.lookup(forwarder).expect("forwarder fn").item else {
        panic!("ck_op_bump should be a fn");
    };
    assert_eq!(
        entry.op(bump),
        Some(expected),
        "`bump` binds to `ck_op_bump`"
    );
    assert!(
        entry.needs_instance(bump),
        "a forwarded op needs a receiver at its call site"
    );
}

/// A row whose forwarder is absent (the desugar could not read the
/// parameter list) leaves the operation unbound — the honest **E0507**,
/// unchanged.
#[test]
fn an_unforwarded_operation_is_still_e0507() {
    let tally_src = "mod Tally\n\neffect Tally {\n  fn bump(n: Int) -> Unit\n}\n";
    let counter_src = "mod Counter\n\nrecord Counter {\n  id: ActorId,\n}\n";
    let tally = tree_of(0, tally_src);
    let counter = tree_of(1, counter_src);
    let mut interner = Interner::new();
    let effects = collect_project_effects(
        [
            ModuleSource {
                tree: &tally,
                src: tally_src,
            },
            ModuleSource {
                tree: &counter,
                src: counter_src,
            },
        ],
        &mut interner,
    );
    let linked = link_project(
        [
            ModuleFile {
                tree: &tally,
                src: tally_src,
                role: FileRole::Impl,
            },
            ModuleFile {
                tree: &counter,
                src: counter_src,
                role: FileRole::Impl,
            },
        ],
        &mut interner,
    );
    let rows = [ActorProviderRow {
        effect: "Tally".to_owned(),
        span: ck_span::Span::new(FileId(1), ck_span::BytePos(0), ck_span::BytePos(0)),
        receiver_ops: Vec::new(),
    }];
    let out = collect_project_providers(
        [
            page(ModuleSource {
                tree: &tally,
                src: tally_src,
            }),
            ProviderSource {
                module: ModuleSource {
                    tree: &counter,
                    src: counter_src,
                },
                actor_provides: &rows,
            },
        ],
        &linked,
        &effects.table,
        &mut interner,
    );
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].code, "E0507");
    assert!(
        out.diagnostics[0].message.contains("`bump`"),
        "{}",
        out.diagnostics[0].message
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
    let rows = [ActorProviderRow {
        effect: "Nope".to_owned(),
        span: ck_span::Span::new(FileId(0), ck_span::BytePos(0), ck_span::BytePos(4)),
        receiver_ops: Vec::new(),
    }];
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
