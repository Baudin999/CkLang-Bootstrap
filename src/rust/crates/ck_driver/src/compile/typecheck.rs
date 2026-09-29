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
use ck_hir::{FnId, Interner, ModuleId};
use ck_load::LoadedProject;
use ck_resolve::{
    FnOrigin, LinkedProject, ProjectEffectTable, ProjectModuleTable, ResolvedBody, lower_body,
    resolve_module_bodies,
};
use ck_syntax::{FnDecl, SyntaxNode};
use ck_types::{
    ParsedModule, Ty, TypeckResults, build_coherence_table, build_field_types, build_payload_types,
    build_trait_methods, check_field_rules, check_fn_body, check_impl_conformance,
    check_type_heads, check_value_param_args, lift_signatures,
};

use crate::matcher_eval::MatcherHarness;

use super::{CompileError, Tables};

/// Which fn bodies the pass checks. The run path (`actor` / `fn main`) checks
/// the program's functions; the test path additionally checks every `test fn`
/// body, so a type error inside a test is a diagnostic, not a codegen panic.
#[derive(Clone, Copy)]
pub(super) enum Surface {
    /// The run path: every function that is part of the program.
    Run,
    /// The test path (`ckc test`): the program's functions **and** every
    /// `test fn` body, so a type error inside a test is a rendered
    /// diagnostic, not a codegen surprise.
    Tests,
}

impl Surface {
    /// Whether a function of this origin belongs to the surface.
    ///
    /// The **only** thing an origin decides. A `test fn` body is off the run
    /// path because a test is not part of the program — not because a test fn
    /// is a different kind of function. Impl methods and top-level fns are
    /// program code and are always checked; treating an impl method as
    /// something other than a function is the defect
    /// [`ck_resolve::module_fns`] exists to prevent.
    fn includes(self, origin: FnOrigin) -> bool {
        match self {
            Self::Run => origin != FnOrigin::Test,
            Self::Tests => true,
        }
    }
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
    harness: Option<&MatcherHarness>,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    surface: Surface,
    interner: &mut Interner,
) -> Result<Tables, CompileError> {
    let (tables, diags) = run_type_cascade(
        loaded, app_root, harness, linked, effects, surface, interner,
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
    harness: Option<&MatcherHarness>,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    surface: Surface,
    interner: &mut Interner,
) -> (Tables, Vec<Diagnostic>) {
    let mut diags: Vec<Diagnostic> = Vec::new();
    // The entry-ABI arity law (E0763) — checked here rather than in either
    // caller because this is the one pass `ckc run` and `ckc check` share, and
    // the two disagreeing about `fn main(x: Int)` is the defect it closes.
    diags.extend(super::entry_abi::arity_refusal(loaded, app_root));
    // Settle the `LiteralClaims` table first (the marker-uniqueness / no-marker
    // diagnostics + the per-claim synthesized captures records the conformance
    // check substitutes for `Literal`'s `Captures` placeholder). Runs before the
    // table cascade so `check_impl_conformance` sees the synthesis.
    let claim_table = super::literal_claims::settle_literal_claims(
        loaded, app_root, harness, linked, interner, &mut diags,
    );
    let pages = closure_type_pages(loaded, linked, interner);
    let mut tables = build_closure_tables(
        &pages,
        &linked.modules,
        interner,
        claim_table.captures_by_fn(),
        &mut diags,
    );
    // The config roots against the schema's `Fn` field types (E0611): the one
    // check that needs the lifted signatures, so it lives with them.
    diags.extend(crate::config::root_signature_diagnostics(
        loaded,
        app_root,
        linked,
        &tables.signatures,
        &tables.field_types,
        interner,
    ));
    // The const-eval body provider is built over the WHOLE closure (stdlib
    // included) so a size-generic impl head's result arithmetic folds through the
    // cross-page `Add` impl body and `Floor::iadd` leaf during checking.
    tables.const_eval = build_closure_const_eval(loaded, linked, effects, interner);
    // Settle the §2a routing seats (the payload law's mark channel) BEFORE the
    // body walk: the checker records each marked expression at its seated type,
    // and the lowering sites read the width rows off `tables.seat_consts`.
    let (type_seats, seat_widths, seat_diags) =
        super::seat_resolve::resolve_desugar_seats(loaded, linked, &tables, interner);
    tables.type_seats = type_seats;
    tables.seat_consts = seat_widths;
    diags.extend(seat_diags);
    // PLACEMENT (owner ruling #43): fold the record-offset law over the
    // declared roster, so the boot's placement placeholders lower to their
    // instances' field addresses in the program plex. Runs after the widths
    // because an instance's Σ INCLUDES its mailbox ring, which those widths
    // size — one fold, one set of numbers.
    let (plex, plex_seats, plex_diags) =
        super::placement::resolve(loaded, linked, &tables, &tables.seat_consts, interner);
    tables.plex = plex;
    tables.plex_seats = plex_seats;
    diags.extend(plex_diags);
    tables.impl_templates = check_bodies(
        loaded, app_root, linked, effects, &tables, surface, interner, &mut diags,
    );
    // Ruling 3: which bodies need their caller's bound, settled once the
    // tables they are checked against are complete.
    tables.bound_templates =
        super::bound_templates::find_bound_templates(loaded, linked, effects, &tables, interner);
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
    harness: Option<&MatcherHarness>,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> Vec<Diagnostic> {
    run_type_cascade(
        loaded,
        app_root,
        harness,
        linked,
        effects,
        Surface::Run,
        interner,
    )
    .1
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
        resolved_pages.push((&*f.tree, f.src.as_str(), scope, resolved));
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
            Some((&*f.tree, f.src.as_str(), module))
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
    // The SHAPE tables first — a record's field types and a `data` variant's
    // payload types. They raise no diagnostic and consume no other table, and
    // nothing downstream of them writes interner state they read: every builder
    // in this cascade takes `&mut Interner` only to `intern` identifier text,
    // and the one allocation the cascade performs (`alloc_impl`, inside
    // `build_coherence_table`) mints an id no shape table looks at. Their old
    // position — after coherence — was arbitrary; here they precede the size
    // pricing, which reads exactly these two tables through `InternerLayout`.
    let field_types = build_field_types(page_iter(), project, interner);
    let payload_types = build_payload_types(page_iter(), project, interner);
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
    // Price every declared type application, once, into the project size table.
    // Its own statement rather than a step inside a builder: the layout adapter
    // borrows the interner immutably and every builder wants it mutably.
    let sizes = super::sizing::price_declared_types(interner, &field_types, &payload_types);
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
    diags.extend(check_field_rules(
        page_iter(),
        project,
        &coherence,
        &field_types,
        interner,
    ));
    Tables {
        signatures,
        coherence,
        trait_methods,
        // Filled by the caller (`run_type_cascade`) over the whole closure —
        // the table builders have no resolved bodies to lower here.
        const_eval: ck_types::ConstEvalBodies::new(),
        field_types,
        payload_types,
        sizes,
        // Filled by the caller (`run_type_cascade`) once the field/payload
        // tables exist — the seat resolution reads the shared ABI rows.
        type_seats: ck_types::SeatTypes::new(),
        seat_consts: std::collections::HashMap::new(),
        plex_seats: std::collections::HashMap::new(),
        plex: super::placement::ProgramPlex::default(),
        bound_templates: super::bound_templates::BoundTemplates::new(),
        impl_templates: super::impl_templates::ImplTemplates::new(),
    }
}

/// Type-check every app-owned `fn` body against the project-global `tables`,
/// and every impl method whose impl binds something, in the app or the stdlib:
/// what its checked body mentions of those binders is the stamp key its calls
/// use ([`super::impl_templates`]), and this is the one check each body gets.
/// Only app-owned bodies report here; the stdlib answers to its own gate
/// (`scripts/test-stdlib.sh`). Each module is resolved once; bodies are keyed
/// by `FnId` through `bodies_by_fn`, so the walk never depends on a positional
/// body cursor (which an actor slot would desync).
#[allow(clippy::too_many_arguments)] // the per-module check threads the closure inputs (loaded, root, link, effects, tables, surface) plus the interner and diagnostic sink through one entry point.
fn check_bodies(
    loaded: &LoadedProject,
    app_root: &Path,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    tables: &Tables,
    surface: Surface,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> super::impl_templates::ImplTemplates {
    let mut templates = super::impl_templates::ImplTemplates::new();
    for f in loaded.module_files() {
        let app = f.path.starts_with(app_root);
        let Some(module_id) = f
            .module_name()
            .and_then(|m| linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let Some(scope) = linked.modules.scope(module_id) else {
            continue;
        };
        let fns = ck_resolve::module_fns(&f.tree, &f.src, scope, interner);
        let binds = |m: &ck_resolve::ModuleFn<'_>| {
            m.enclosing_impl.is_some()
                && tables
                    .signatures
                    .fn_signature(m.id)
                    .is_some_and(|s| !s.type_params.is_empty())
        };
        if !app && !fns.iter().any(binds) {
            continue;
        }
        let resolved =
            resolve_module_bodies(&f.tree, &f.src, scope, &linked.modules, effects, interner);
        // The value-parameter argument-form check (E0742,
        // `plan_parameters.md` §4): value slots take literal arguments only
        // until the const-eval fork lands. Same whole-tree walk the fixture
        // harness runs via `type_check_module`.
        if app {
            check_value_param_args(&f.tree, &f.src, scope, interner, diags);
            // Every type position names a type, used or not (E0301).
            check_type_heads(&f.tree, &f.src, scope, interner, diags);
        }
        let mut discarded = Vec::new();
        for m in &fns {
            let reported = app && surface.includes(m.origin);
            if !reported && !binds(m) {
                continue;
            }
            let sink = if reported {
                &mut *diags
            } else {
                &mut discarded
            };
            let checked = check_one_body(
                m.id, m.decl, &f.src, scope, &resolved, tables, interner, sink,
            );
            if let (true, Some(types), Some(sig)) =
                (binds(m), checked, tables.signatures.fn_signature(m.id))
            {
                let used =
                    ck_types::binders_in_use(&sig.type_params, (&sig.params, &sig.ret), &types);
                templates.insert(m.id, used);
            }
        }
    }
    templates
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
        &tables.type_seats,
        src,
        scope,
        interner,
        &mut discarded,
    )
}

/// Type-check one function's body against the project-global tables, pushing any
/// diagnostic into `diags`, and answer its checked results. Identity was settled by
/// [`ck_resolve::module_fns`] — where the function was declared is not a
/// question this asks. The body is located by `FnId` through `bodies_by_fn`; a
/// function with no body or no lifted signature is skipped, having been
/// diagnosed upstream.
#[allow(clippy::too_many_arguments)] // mirrors `check_fn_body`'s own irreducible input set: the fn id, its decl, source, scope, resolved bodies, the project tables, the interner, and the diagnostic sink.
fn check_one_body(
    fn_id: FnId,
    fn_decl: FnDecl<'_>,
    src: &str,
    scope: &ck_hir::ModuleScope,
    resolved: &ck_resolve::ResolvedModule,
    tables: &Tables,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Option<ck_types::TypeckResults> {
    let &body_idx = resolved.bodies_by_fn.get(&fn_id)?;
    let body_node = fn_decl.body()?;
    let signature = tables.signatures.fn_signature(fn_id).cloned()?;
    let resolved_body = &resolved.bodies[body_idx];
    let hir = lower_body(body_node, resolved_body, src, interner);
    let results = check_fn_body(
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
        &tables.type_seats,
        src,
        scope,
        interner,
        diags,
    );
    Some(results)
}

/// Render each app-owned diagnostic against its own file (path + source text
/// resolved from the span's `FileId`). Only reached with a non-empty, already
/// app-filtered list.
fn render_app_diags(loaded: &LoadedProject, diags: &[Diagnostic]) -> String {
    crate::load::render_loaded_diags(loaded, diags)
}
