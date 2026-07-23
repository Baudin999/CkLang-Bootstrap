//! The **per-actor arena-size query** — the `--mem` static analysis.
//!
//! Under the §2a desugar (`plan_actor_state.md` §3) the actor's region **is
//! the actor record**: its `let mut` bindings are fields, the `id` header is a
//! field, and (with the mailbox/region slice) the mailbox will be a field too
//! — so the region size is **just the ordinary record fold over the actor
//! record**, no actor-special `sizeof` arm, no second law. This module sizes
//! the app's entry actor by looking its desugared record up on its module
//! scope and folding it through the ONE generic record-layout law
//! (`ck_types::arena_size` · `type_size`). A field of an unbounded type (a
//! bare `String`, an un-`N`'d `List`) is reported **as unbounded**, never
//! guessed.

use std::path::Path;

use ck_hir::{Interner, ItemRef};
use ck_types::{
    ArenaSize, InternerLayout, ParsedModule, Ty, arena_size, build_field_types, build_payload_types,
};

use super::{CompileError, analyze_closure, render_closure_diagnostics};

/// Compute the per-actor [`ArenaSize`] of the app's entry `actor` — the plain
/// record fold over its §2a-desugared record (`plan_actor_state.md` §3). Loads
/// the closure (app + injected stdlib), finds the first app file that declared
/// an actor (the loader's keyword-driven `actors` names), resolves the record
/// on the module scope, and folds it. Call-stack and mailbox regions are `0`
/// this slice (the mailbox becomes a record field with the routing slice).
///
/// # Errors
/// [`CompileError::FrontEnd`] if the closure raises a front-end diagnostic;
/// [`CompileError::NoMain`] if the app declares no `actor` to size.
pub fn actor_arena_size(app_root: &Path, stdlib_root: &Path) -> Result<ArenaSize, CompileError> {
    let crate::load::ClosureLoad {
        loaded,
        diagnostics,
    } = crate::load::closure_load(app_root, stdlib_root);
    if let Some(rendered) = render_closure_diagnostics(&diagnostics) {
        return Err(CompileError::FrontEnd(rendered));
    }

    let mut interner = Interner::new();
    // Arena sizing emits no object, so the backend level is inert — the
    // validated default keeps it out of the query's signature.
    let analysis = analyze_closure(&loaded, &mut interner, ck_codegen::BackendOpt::default());

    // The type-layout facts the size walk reads: every closure module's record /
    // variant field types (a binding may name a cross-module record), plus the
    // built-in `List` id resolved through the entry actor's scope.
    let pages: Vec<ParsedModule<'_>> = loaded
        .module_files()
        .filter_map(|f| {
            let module = analysis
                .linked
                .modules
                .module(interner.intern(f.module_name()?))?;
            Some(ParsedModule {
                tree: &f.tree,
                src: &f.src,
                module,
            })
        })
        .collect();
    let field_types = build_field_types(
        pages.iter().copied(),
        &analysis.linked.modules,
        &mut interner,
    );
    let payload_types = build_payload_types(
        pages.iter().copied(),
        &analysis.linked.modules,
        &mut interner,
    );

    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        let Some(actor_name) = f.actors.first() else {
            continue;
        };
        let Some(scope) = f
            .module_name()
            .and_then(|m| analysis.linked.modules.module(interner.intern(m)))
            .and_then(|id| analysis.linked.modules.scope(id))
        else {
            continue;
        };
        let Some(ItemRef::Type(record_id)) =
            scope.lookup(interner.intern(actor_name)).map(|e| e.item)
        else {
            continue;
        };
        // The region IS the record (§3): one fold over the actor record.
        let record_ty = Ty::nominal(record_id, Vec::new());
        let list_id = scope
            .lookup(interner.intern("List"))
            .and_then(|e| match e.item {
                ItemRef::Type(id) => Some(id),
                _ => None,
            });
        let layout = InternerLayout::new(&interner, &field_types, &payload_types, list_id);
        return Ok(arena_size(&[record_ty], &[], &layout));
    }

    Err(CompileError::NoMain(format!(
        "ckc: no `actor` declared in the app at `{}` to size",
        app_root.display()
    )))
}
