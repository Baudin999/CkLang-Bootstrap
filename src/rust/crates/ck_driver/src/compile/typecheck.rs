//! Whole-closure type-check pass for the run / test path (slice A1).
//!
//! The single-file path ([`super::compile_main_object`]) runs the `ck_types`
//! cascade before lowering; the project / test paths historically did not, so a
//! type or effect error surfaced as a codegen `Unsupported` panic instead of a
//! rendered diagnostic. This module closes that fork: it runs the *same* cascade
//! the single-file path runs, but over the **whole project closure** (app +
//! injected stdlib), so cross-module refs (a stdlib `Log` effect, a `StdoutLog`
//! provider's surface) bind for the table builders.
//!
//! Two responsibilities, both integration-only (it *calls* `ck_types`' public
//! API, it does not modify it):
//!
//! 1. **Project-global tables.** [`build_closure_tables`] feeds every closure
//!    module page to each builder (`lift_signatures` / `build_coherence_table` /
//!    `build_trait_methods` / `build_field_types` / `check_field_rules` /
//!    `build_payload_types`), so a coherence / trait / field-rule collision that
//!    spans two modules is seen. The single-module [`super::build_tables`] is the
//!    same cascade over one page.
//! 2. **Per-fn bodies.** [`check_app_fn_bodies`] type-checks every **app-owned**
//!    `fn` body (and, on the test path, every `test fn` body) via
//!    [`check_fn_body`], keyed by `FnId` through `bodies_by_fn` — never a
//!    positional cursor, so an actor slot body never desyncs the walk. The
//!    actor's `spawn` slot body is checked too (LC1, closing the
//!    TY2-actor-extension sliver): it is not a `fn` (no [`FnDecl`], no lifted
//!    signature), so it goes through [`ck_types::check_slot_body`], keyed by
//!    the body node's span through `slot_bodies`.
//!
//! Only diagnostics whose span falls in an **app-owned** file are surfaced: the
//! injected stdlib reconciles against its own `trap.md` (mirroring
//! [`crate::load::closure_load`]), so a stdlib-internal table gap is not the
//! app's error. Any surviving diagnostic returns as [`CompileError::FrontEnd`]
//! before a single object byte is emitted.
//!
//! **LC1 — the lowering sites read the same results.** This pass used to gate
//! and *discard* the per-body `TypeckResults`; the Floor IR then lowered with
//! `TypeckResults::default()`. [`typecheck_app_closure`] now returns the
//! project-global [`Tables`], and the lowering-site helpers below
//! ([`fn_body_types`] / [`slot_body_types`]) re-run the body checker against
//! them for the **exact HIR body being lowered** — so the Floor IR's per-node
//! type side-table is real on the run / test / actor / mem paths.

use std::collections::HashMap;
use std::path::Path;

use ck_diag::Diagnostic;
use ck_hir::{FnId, Interner, ItemRef, ModuleId};
use ck_load::LoadedProject;
use ck_resolve::{
    LinkedProject, ProjectEffectTable, ProjectModuleTable, ResolvedBody, lower_body,
    resolve_module_bodies,
};
use ck_syntax::{ActorDecl, DeclHead, FnDecl, SyntaxNode, child_nodes};
use ck_types::{
    ParsedModule, Ty, TypeckResults, build_coherence_table, build_field_types, build_payload_types,
    build_receive_sets, build_spawn_sigs, build_trait_methods, check_field_rules, check_fn_body,
    check_impl_conformance, check_receive_body, check_receive_slot_uniqueness, check_slot_body,
    check_value_param_args, lift_signatures, receive_message_ty,
};

use super::{CompileError, Tables};

/// Which fn bodies the pass checks. The run path (`actor` / `fn main`) checks
/// only ordinary `fn`s; the test path additionally checks every `test fn` body,
/// so a type error inside a test is a diagnostic, not a codegen panic.
#[derive(Clone, Copy)]
pub(super) enum Surface {
    /// The run path: check ordinary `fn` bodies only.
    Run,
    /// The test path: check ordinary `fn` bodies **and** `test fn` bodies.
    Tests,
}

/// Type-check the app-owned surface of the loaded closure with the same cascade
/// [`super::compile_main_object`] runs single-file, but project-global. Returns
/// the project-global [`Tables`] on a clean surface (the lowering sites re-check
/// each body against them to obtain its `TypeckResults`, LC1);
/// [`CompileError::FrontEnd`] carrying the rendered diagnostics if any app-owned
/// type / effect / coherence / field error fires.
///
/// # Errors
/// [`CompileError::FrontEnd`] if any app-owned module raises a type-stage
/// diagnostic — surfaced before any object is emitted.
pub(super) fn typecheck_app_closure(
    loaded: &LoadedProject,
    app_root: &Path,
    stdlib_root: Option<&Path>,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    surface: Surface,
    interner: &mut Interner,
) -> Result<Tables, CompileError> {
    let (tables, diags) = run_type_cascade(
        loaded,
        app_root,
        stdlib_root,
        linked,
        effects,
        surface,
        interner,
    );
    if diags.is_empty() {
        return Ok(tables);
    }
    Err(CompileError::FrontEnd(render_app_diags(loaded, &diags)))
}

/// Run the app-owned type-check cascade and return the project-global [`Tables`]
/// paired with the app-filtered, structured diagnostics. The shared core of the
/// two callers — [`typecheck_app_closure`] (the run / test gate, which wraps a
/// non-empty result into a rendered [`CompileError::FrontEnd`]) and
/// [`app_type_diagnostics`] (the `ckc check` path, which renders per file
/// itself). One cascade over one body walk, so check and run can never disagree
/// on whether a body is well-typed.
fn run_type_cascade(
    loaded: &LoadedProject,
    app_root: &Path,
    stdlib_root: Option<&Path>,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    surface: Surface,
    interner: &mut Interner,
) -> (Tables, Vec<Diagnostic>) {
    let mut diags: Vec<Diagnostic> = Vec::new();
    // Settle the `LiteralClaims` table first (the marker-uniqueness / no-marker
    // diagnostics + the per-claim synthesized captures records the conformance
    // check substitutes for `Literal`'s `Captures` placeholder). Runs before the
    // table cascade so `check_impl_conformance` sees the synthesis.
    let claim_table = super::literal_claims::settle_literal_claims(
        loaded,
        app_root,
        stdlib_root,
        linked,
        interner,
        &mut diags,
    );
    let pages = closure_type_pages(loaded, linked, interner);
    let mut tables = build_closure_tables(
        &pages,
        &linked.modules,
        interner,
        claim_table.captures_by_fn(),
        &mut diags,
    );
    // The const-eval body provider is built over the WHOLE closure (stdlib
    // included) so a size-generic impl head's result arithmetic folds through the
    // cross-page `Add` impl body and `Floor::iadd` leaf during checking.
    tables.const_eval = build_closure_const_eval(loaded, linked, effects, interner);
    check_app_fn_bodies(
        loaded, app_root, linked, effects, &tables, surface, interner, &mut diags,
    );
    // Keep only diagnostics landing in an app-owned file: the injected stdlib
    // reconciles against its own `trap.md`, so its internal gaps are not the
    // app's error (mirrors `crate::load::closure_load`).
    diags.retain(|d| {
        loaded
            .path_of(d.span.file)
            .is_some_and(|p| p.starts_with(app_root))
    });
    (tables, diags)
}

/// The app-owned **type-stage** diagnostics of the loaded closure, returned
/// structured (not rendered) so [`crate::load::closure_load`] can fold them into
/// the check path — this is what makes `ckc check <dir>` surface the SAME type
/// errors `ckc run` would (F5a). It runs the identical [`run_type_cascade`] the
/// run path gates on, at [`Surface::Run`]. The caller only reaches it on a
/// resolution-clean app closure, exactly as [`super::compile_project_object`]
/// reaches [`typecheck_app_closure`] only after `closure_load` is app-clean — so
/// the type checker never runs over a broken parse and manufactures cascades.
pub(crate) fn app_type_diagnostics(
    loaded: &LoadedProject,
    app_root: &Path,
    stdlib_root: Option<&Path>,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> Vec<Diagnostic> {
    run_type_cascade(
        loaded,
        app_root,
        stdlib_root,
        linked,
        effects,
        Surface::Run,
        interner,
    )
    .1
}

/// Build the project-global [`Tables`] over the loaded closure **without**
/// gating (LC1, the `--mem` sizing query): the table-builder diagnostics are
/// discarded because the query only runs after `ckc run`'s own
/// [`typecheck_app_closure`] gate has already surfaced them — the sizing pass is
/// a pure read, never a second reporting surface.
pub(super) fn closure_tables(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    interner: &mut Interner,
) -> Tables {
    let pages = closure_type_pages(loaded, linked, interner);
    let mut discarded: Vec<Diagnostic> = Vec::new();
    // A pure sizing read — no claim settle, so the `Captures` reconciliation map
    // is empty (its diagnostics, if any, already surfaced at the run gate).
    build_closure_tables(
        &pages,
        &linked.modules,
        interner,
        &HashMap::new(),
        &mut discarded,
    )
}

/// Build the const-eval body provider over the whole loaded closure: resolve
/// every module file's bodies (stdlib included) and lower each fn into the
/// provider, so a size-generic impl head's result arithmetic (`String<sa + sb>`)
/// folds through the real cross-page `Add` impl body and `Floor::iadd` leaf.
fn build_closure_const_eval(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> ck_types::ConstEvalBodies {
    let mut resolved_pages = Vec::new();
    for f in loaded.module_files() {
        let Some(module) = f
            .module_name()
            .and_then(|m| linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let Some(scope) = linked.modules.scope(module) else {
            continue;
        };
        let resolved =
            resolve_module_bodies(&f.tree, &f.src, scope, &linked.modules, effects, interner);
        resolved_pages.push((&f.tree, f.src.as_str(), scope, resolved));
    }
    ck_cktest::build_const_eval_bodies(
        resolved_pages
            .iter()
            .map(|(tree, src, scope, resolved)| (*tree, *src, *scope, resolved)),
        interner,
    )
}

/// One `(tree, src, module)` page per closure module file, resolved to its
/// linker-assigned [`ModuleId`]. A file with no module name or no linked module
/// is skipped (already diagnosed upstream). The single-file cascade's page list
/// is `std::iter::once`; this is its closure form.
fn closure_type_pages<'a>(
    loaded: &'a LoadedProject,
    linked: &LinkedProject,
    interner: &mut Interner,
) -> Vec<(&'a SyntaxNode, &'a str, ModuleId)> {
    loaded
        .module_files()
        .filter_map(|f| {
            let module = linked.modules.module(interner.intern(f.module_name()?))?;
            Some((&f.tree, f.src.as_str(), module))
        })
        .collect()
}

/// Build the six project-global type-check tables over *every* closure page,
/// folding the coherence / trait / field-rule diagnostics into `diags`. The
/// closure form of [`super::build_tables`]: same cascade, an N-page iterator
/// instead of one. Each builder is re-fed a fresh page iterator (the pages are
/// borrowed, so re-iterating is free).
fn build_closure_tables(
    pages: &[(&SyntaxNode, &str, ModuleId)],
    project: &ProjectModuleTable,
    interner: &mut Interner,
    literal_captures: &HashMap<FnId, Ty>,
    diags: &mut Vec<Diagnostic>,
) -> Tables {
    let page_iter = || {
        pages
            .iter()
            .map(|&(tree, src, module)| ParsedModule { tree, src, module })
    };
    let signatures = lift_signatures(page_iter(), project, interner);
    // Trait methods first: the coherence key reads each trait's input positions
    // (`plan_traits §1a`) from this table to key an impl by its operand arity.
    let (trait_methods, trait_diags) = build_trait_methods(page_iter(), project, interner);
    let glyph_methods = ck_cktest::standard_glyph_methods(interner);
    let (coherence, coherence_diags) = build_coherence_table(
        page_iter(),
        project,
        &trait_methods,
        interner,
        &glyph_methods,
    );
    diags.extend(coherence_diags);
    diags.extend(trait_diags);
    // T-1b conformance (debt #36): each impl method's signature vs its trait's
    // declaration, under the impl head's type-argument substitution (E0751).
    diags.extend(check_impl_conformance(
        page_iter(),
        project,
        &signatures,
        &trait_methods,
        interner,
        &glyph_methods,
        literal_captures,
    ));
    let field_types = build_field_types(page_iter(), project, interner);
    diags.extend(check_field_rules(
        page_iter(),
        project,
        &coherence,
        &field_types,
        interner,
    ));
    let payload_types = build_payload_types(page_iter(), project, interner);
    let receive_sets = build_receive_sets(page_iter(), project, interner);
    let spawn_sigs = build_spawn_sigs(page_iter(), project, interner);
    Tables {
        signatures,
        coherence,
        trait_methods,
        // Filled by the caller (`run_type_cascade`) over the whole closure —
        // the table builders have no resolved bodies to lower here.
        const_eval: ck_types::ConstEvalBodies::new(),
        field_types,
        payload_types,
        receive_sets,
        spawn_sigs,
    }
}

/// Type-check every app-owned `fn` body (and, on the [`Surface::Tests`] path,
/// every `test fn` body) against the project-global `tables`. Each module is
/// resolved once; bodies are keyed by `FnId` through `bodies_by_fn`, so the walk
/// never depends on a positional body cursor (which an actor slot would desync).
#[allow(clippy::too_many_arguments)] // the per-module check threads the closure inputs (loaded, root, link, effects, tables, surface) plus the interner and diagnostic sink through one entry point.
fn check_app_fn_bodies(
    loaded: &LoadedProject,
    app_root: &Path,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    tables: &Tables,
    surface: Surface,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) {
    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        let Some(module_id) = f
            .module_name()
            .and_then(|m| linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let Some(scope) = linked.modules.scope(module_id) else {
            continue;
        };
        let resolved =
            resolve_module_bodies(&f.tree, &f.src, scope, &linked.modules, effects, interner);
        // The value-parameter argument-form check (E0742,
        // `plan_parameters.md` §4): value slots take literal arguments only
        // until the const-eval fork lands. Same whole-tree walk the fixture
        // harness runs via `type_check_module`.
        check_value_param_args(&f.tree, &f.src, scope, interner, diags);
        for node in child_nodes(&f.tree) {
            if let Some(DeclHead::Actor(actor)) = DeclHead::from_node(node) {
                // MA3c-1: one `receive` slot per message type (E0737) — the
                // per-actor dispatch is a tag → handler table, so a second
                // slot for one type has nowhere to live.
                check_receive_slot_uniqueness(actor, &f.src, scope, interner, diags);
                check_spawn_slot_bodies(actor, &f.src, scope, &resolved, tables, interner, diags);
                check_receive_slot_bodies(actor, &f.src, scope, &resolved, tables, interner, diags);
                continue;
            }
            let Some(fn_decl) = fn_to_check(node, surface) else {
                continue;
            };
            check_one_body(fn_decl, &f.src, scope, &resolved, tables, interner, diags);
        }
    }
}

/// Type-check each `spawn` slot body of an app-owned actor (LC1 — the
/// TY2-actor-extension sliver closed). A slot body is keyed by its block node's
/// span through `slot_bodies`; a slot the resolver never paired (malformed,
/// already diagnosed upstream) is skipped. A slot has no `FnDecl` and no lifted
/// signature, so it goes through [`check_slot_body`]: every in-body diagnostic
/// fires as in a `fn` body, but the slot's declared `-> Ret` boundary is not
/// asserted (lifting slot signatures is a later `ck_types` slice).
fn check_spawn_slot_bodies(
    actor: ActorDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    resolved: &ck_resolve::ResolvedModule,
    tables: &Tables,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) {
    // MA3c-2a: the actor's state-field declared types, seeded so bare state
    // reads inside the spawn body synthesize their manifest types.
    let state_seeds = ck_types::actor_state_seeds(actor, src, scope, interner);
    for slot in actor.spawn_slots() {
        let Some(body_node) = slot.body() else {
            continue;
        };
        let Some(resolved_body) = resolved.slot_bodies.get(&body_node.span) else {
            continue;
        };
        let hir = lower_body(body_node, resolved_body, src, interner);
        check_slot_body(
            &hir,
            Some(body_node),
            resolved_body,
            &state_seeds,
            &tables.signatures,
            &tables.coherence,
            &tables.trait_methods,
            &tables.const_eval,
            &tables.field_types,
            &tables.payload_types,
            &tables.receive_sets,
            &tables.spawn_sigs,
            src,
            scope,
            interner,
            diags,
        );
    }
}

/// Type-check each `receive<T>` slot body of an app-owned actor (`MA2c` — the
/// seeded-binder checker entry). A receive body is keyed by its block node's
/// span through `slot_bodies`, like a `spawn` slot's; unlike a `spawn` slot it
/// checks through [`check_receive_body`], which seeds the message binder from
/// the slot's declared `receive<T>` argument and the ambient `sender` as the
/// opaque `Actor<_>` before the walk. Sends inside the body check against the
/// project-global receive-set table exactly as sends anywhere else do.
fn check_receive_slot_bodies(
    actor: ActorDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    resolved: &ck_resolve::ResolvedModule,
    tables: &Tables,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) {
    // MA3c-2a: the state-field seeds, exactly as the spawn-slot check's.
    let state_seeds = ck_types::actor_state_seeds(actor, src, scope, interner);
    for slot in actor.receive_slots() {
        let Some(body_node) = slot.body() else {
            continue;
        };
        let Some(resolved_body) = resolved.slot_bodies.get(&body_node.span) else {
            continue;
        };
        let (message_ty, _) = receive_message_ty(slot, src, scope, interner);
        let hir = lower_body(body_node, resolved_body, src, interner);
        check_receive_body(
            &hir,
            Some(body_node),
            slot.pattern(),
            message_ty,
            resolved_body,
            &state_seeds,
            &tables.signatures,
            &tables.coherence,
            &tables.trait_methods,
            &tables.const_eval,
            &tables.field_types,
            &tables.payload_types,
            &tables.receive_sets,
            &tables.spawn_sigs,
            src,
            scope,
            interner,
            diags,
        );
    }
}

/// The per-body `TypeckResults` for the **exact HIR `fn` body a lowering site is
/// about to lower** (LC1), re-checked against the project-global [`Tables`].
///
/// The diagnostics of this re-check are discarded deliberately: an app-owned
/// body was already gated by [`typecheck_app_closure`] (the same walk over the
/// same body — this can only repeat what was surfaced), and a stdlib body's
/// diagnostics reconcile against the stdlib's own `trap.md` (mirroring
/// [`crate::load::closure_load`]) — never the app's error. A fn with no lifted
/// signature (already diagnosed upstream) yields empty results: the Floor IR
/// side-table then stays honestly absent for that body — downstream reads report
/// "untyped", never a guess.
#[allow(clippy::too_many_arguments)] // mirrors `check_fn_body`'s irreducible input set: the decl, its HIR + resolver output, the fn id, the project tables, source, scope, and the interner.
pub(crate) fn fn_body_types(
    fn_decl: FnDecl<'_>,
    hir: &ck_hir::Body,
    resolved_body: &ResolvedBody,
    fn_id: FnId,
    tables: &Tables,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
) -> TypeckResults {
    let Some(signature) = tables.signatures.fn_signature(fn_id).cloned() else {
        // Fail-soft (no lifted signature): still carry the settled leaf
        // snapshot so the lowering pass classifies scalars honestly.
        return TypeckResults {
            leaf_reprs: interner.settle_leaf_reprs(),
            ..TypeckResults::default()
        };
    };
    let mut discarded: Vec<Diagnostic> = Vec::new();
    check_fn_body(
        fn_decl,
        hir,
        resolved_body,
        &signature,
        &tables.signatures,
        &tables.coherence,
        &tables.trait_methods,
        &tables.const_eval,
        &tables.field_types,
        &tables.payload_types,
        &tables.receive_sets,
        &tables.spawn_sigs,
        src,
        scope,
        interner,
        &mut discarded,
    )
}

/// The per-body `TypeckResults` for the **exact HIR slot body a lowering site is
/// about to lower** (LC1) — the actor `spawn`-slot twin of [`fn_body_types`],
/// through [`check_slot_body`]. Diagnostics are discarded for the same reason:
/// [`typecheck_app_closure`] already ran this exact walk over the app-owned slot
/// and surfaced them.
#[allow(clippy::too_many_arguments)] // mirrors `check_slot_body`'s input set plus the MA3c-2a state seeds.
pub(crate) fn slot_body_types(
    hir: &ck_hir::Body,
    body_cst: &SyntaxNode,
    resolved_body: &ResolvedBody,
    state_seeds: &[(ck_span::Span, ck_types::Ty)],
    tables: &Tables,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
) -> TypeckResults {
    let mut discarded: Vec<Diagnostic> = Vec::new();
    check_slot_body(
        hir,
        Some(body_cst),
        resolved_body,
        state_seeds,
        &tables.signatures,
        &tables.coherence,
        &tables.trait_methods,
        &tables.const_eval,
        &tables.field_types,
        &tables.payload_types,
        &tables.receive_sets,
        &tables.spawn_sigs,
        src,
        scope,
        interner,
        &mut discarded,
    )
}

/// The seeded-binder [`TypeckResults`] for the **exact receive-slot HIR body
/// a lowering site is about to hoist** (`MA3c-1` — the [`slot_body_types`]
/// twin over [`check_receive_body`], so the handler lowers with the message
/// binder at its declared `receive<T>` type and the ambient `sender` seeded).
/// Diagnostics are discarded for the same reason as [`fn_body_types`]': the
/// app closure was already gated by [`typecheck_app_closure`], which ran the
/// identical seeded walk.
#[allow(clippy::too_many_arguments)] // mirrors `slot_body_types`' irreducible input set plus the two receive seeds (the pattern CST and the lifted message type).
pub(crate) fn receive_body_types(
    hir: &ck_hir::Body,
    body_cst: &SyntaxNode,
    pattern_cst: Option<&SyntaxNode>,
    message_ty: ck_types::Ty,
    resolved_body: &ResolvedBody,
    state_seeds: &[(ck_span::Span, ck_types::Ty)],
    tables: &Tables,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
) -> TypeckResults {
    let mut discarded: Vec<Diagnostic> = Vec::new();
    check_receive_body(
        hir,
        Some(body_cst),
        pattern_cst,
        message_ty,
        resolved_body,
        state_seeds,
        &tables.signatures,
        &tables.coherence,
        &tables.trait_methods,
        &tables.const_eval,
        &tables.field_types,
        &tables.payload_types,
        &tables.receive_sets,
        &tables.spawn_sigs,
        src,
        scope,
        interner,
        &mut discarded,
    )
}

/// The [`FnDecl`] a top-level declaration contributes to the checked surface: an
/// ordinary `fn` always, a `test fn`'s inner `fn` only on the [`Surface::Tests`]
/// path. Everything else (records, `data`, actors, traits, impls, consts) has no
/// `fn` body this pass checks.
fn fn_to_check(node: &SyntaxNode, surface: Surface) -> Option<FnDecl<'_>> {
    match DeclHead::from_node(node)? {
        DeclHead::Fn(f) => Some(f),
        DeclHead::Test(t) => match surface {
            Surface::Tests => t.inner_fn(),
            Surface::Run => None,
        },
        _ => None,
    }
}

/// Type-check one `fn` declaration's body against the project-global tables,
/// pushing any diagnostic into `diags`. The body is located by `FnId` through
/// `bodies_by_fn`; a decl the resolver never bound (no scope entry, no body, no
/// lifted signature) is skipped — it was already diagnosed upstream.
#[allow(clippy::too_many_arguments)] // mirrors `check_fn_body`'s own irreducible input set: the decl, its source, scope, resolved bodies, the project tables, the interner, and the diagnostic sink.
fn check_one_body(
    fn_decl: FnDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    resolved: &ck_resolve::ResolvedModule,
    tables: &Tables,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) {
    let Some(name) = fn_decl.name() else {
        return;
    };
    let sym = interner.intern(name.text(src));
    let Some(ItemRef::Fn(fn_id)) = scope.lookup(sym).map(|e| e.item) else {
        return;
    };
    let Some(&body_idx) = resolved.bodies_by_fn.get(&fn_id) else {
        return;
    };
    let Some(body_node) = fn_decl.body() else {
        return;
    };
    let Some(signature) = tables.signatures.fn_signature(fn_id).cloned() else {
        return;
    };
    let resolved_body = &resolved.bodies[body_idx];
    let hir = lower_body(body_node, resolved_body, src, interner);
    check_fn_body(
        fn_decl,
        &hir,
        resolved_body,
        &signature,
        &tables.signatures,
        &tables.coherence,
        &tables.trait_methods,
        &tables.const_eval,
        &tables.field_types,
        &tables.payload_types,
        &tables.receive_sets,
        &tables.spawn_sigs,
        src,
        scope,
        interner,
        diags,
    );
}

/// Render each app-owned diagnostic against its own file (path + source text
/// resolved from the span's `FileId`). Only reached with a non-empty, already
/// app-filtered list.
fn render_app_diags(loaded: &LoadedProject, diags: &[Diagnostic]) -> String {
    crate::load::render_loaded_diags(loaded, diags)
}
