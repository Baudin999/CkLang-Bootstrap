//! The **per-actor arena-size query** — the `--mem` static analysis.
//!
//! An actor's `state { … }` block IS an ordinary record (`plan_actor.md` §1·1,
//! the owner's "no difference between `let x: u8 = 1` and `state { x: u8 }`"
//! principle): a value with a **compile-time-computable size** obtained by the
//! ONE generic record-layout law — a record's size is the Σ of its fields'
//! sizes (`ck_types::arena_size` · `walk_record`). This module reads the entry
//! actor's declared `state` field types and sizes them through exactly that
//! law; there is **no** state-specific sizing, no cell, no fabricated/zero
//! number.
//!
//! The state region is the primary, load-bearing term (`plan_actor.md` §1a:
//! `actor_region = header + Σ sizeof(state field) + mailbox + …`). The call
//! stack and mailbox terms are `0` this slice — they depend on lowering the
//! whole body through the (deleted) actor back-end and on `send`/`Mailbox<Msg,
//! N>`, which follow once state-as-record lands. A `state` field of an
//! unbounded type (a bare `String`, an un-`N`'d `List`) is reported **as
//! unbounded**, never guessed (`ck_types::arena_size`'s honesty record).

use std::path::Path;

use ck_hir::{Interner, ItemRef};
use ck_types::{
    ArenaSize, InternerLayout, ParsedModule, Ty, actor_state_seeds, arena_size, build_field_types,
    build_payload_types,
};

use super::{CompileError, analyze_closure, first_actor_decl, render_closure_diagnostics};

/// Compute the per-actor [`ArenaSize`] of the app's entry `actor` from its
/// `state` block, read as an ordinary record. Loads the closure (app + injected
/// stdlib), finds the entry actor, lifts each `state` field's declared type, and
/// sizes the region as the Σ of those types through the generic record-layout
/// law. Call-stack and mailbox regions are `0` this slice (see the module doc).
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
    // variant field types (a `state` field may name a cross-module record), plus
    // the built-in `List` id resolved through the entry actor's scope.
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
        let Some(actor) = first_actor_decl(&f.tree) else {
            continue;
        };
        let Some(module_id) = f
            .module_name()
            .and_then(|m| analysis.linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let Some(scope) = analysis.linked.modules.scope(module_id) else {
            continue;
        };
        return Ok(size_state_region(
            actor,
            &f.src,
            scope,
            &field_types,
            &payload_types,
            &mut interner,
        ));
    }

    Err(CompileError::NoMain(format!(
        "ckc: no `actor` declared in the app at `{}` to size",
        app_root.display()
    )))
}

/// Size one entry actor's `state` block as an ordinary record: lift each field's
/// declared type and Σ them through the generic record-layout law
/// ([`ck_types::arena_size`], `call_chain = []` this slice). A bare-`String` /
/// un-`N`'d-`List` field reports **unbounded**, never a guessed number.
fn size_state_region(
    actor: ck_syntax::ActorDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    field_types: &ck_types::FieldTypeTable,
    payload_types: &ck_types::PayloadTypeTable,
    interner: &mut Interner,
) -> ArenaSize {
    // The `state` block's fields, lifted to their declared types — the record
    // whose size IS the actor's state region.
    let state_tys: Vec<Ty> = actor_state_seeds(actor, src, scope, interner)
        .into_iter()
        .map(|(_, ty)| ty)
        .collect();
    let list_id = scope
        .lookup(interner.intern("List"))
        .and_then(|e| match e.item {
            ItemRef::Type(id) => Some(id),
            _ => None,
        });
    let layout = InternerLayout::new(interner, field_types, payload_types, list_id);
    arena_size(&state_tys, &[], &layout)
}
