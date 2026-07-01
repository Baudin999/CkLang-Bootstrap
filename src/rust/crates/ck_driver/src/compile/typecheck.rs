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
//!    positional cursor, so an actor slot body (which `ck_types` does not yet
//!    pair, and which has no [`FnDecl`] to hand `check_fn_body`) never desyncs
//!    the walk. The actor's `spawn` slot body itself is not checked here: it is
//!    not a `fn`, and a public entry point for a non-`fn` slot is a later
//!    `ck_types` slice (TY2-actor-extension); its transitive `fn` callees *are*
//!    checked, which is where a run-path type error lands.
//!
//! Only diagnostics whose span falls in an **app-owned** file are surfaced: the
//! injected stdlib reconciles against its own `trap.md` (mirroring
//! [`crate::load::closure_load`]), so a stdlib-internal table gap is not the
//! app's error. Any surviving diagnostic returns as [`CompileError::FrontEnd`]
//! before a single object byte is emitted.

use std::path::Path;

use ck_diag::{Diagnostic, render as render_diag};
use ck_hir::{Interner, ItemRef, ModuleId};
use ck_load::LoadedProject;
use ck_resolve::{
    LinkedProject, ProjectEffectTable, ProjectModuleTable, lower_body, resolve_module_bodies,
};
use ck_syntax::{DeclHead, FnDecl, SyntaxNode, child_nodes};
use ck_types::{
    ParsedModule, build_coherence_table, build_field_types, build_payload_types,
    build_trait_methods, check_field_rules, check_fn_body, lift_signatures,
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
/// `Ok(())` on a clean surface; [`CompileError::FrontEnd`] carrying the rendered
/// diagnostics if any app-owned type / effect / coherence / field error fires.
///
/// # Errors
/// [`CompileError::FrontEnd`] if any app-owned module raises a type-stage
/// diagnostic — surfaced before any object is emitted.
pub(super) fn typecheck_app_closure(
    loaded: &LoadedProject,
    app_root: &Path,
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    surface: Surface,
    interner: &mut Interner,
) -> Result<(), CompileError> {
    let pages = closure_type_pages(loaded, linked, interner);
    let mut diags: Vec<Diagnostic> = Vec::new();
    let tables = build_closure_tables(&pages, &linked.modules, interner, &mut diags);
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
    if diags.is_empty() {
        return Ok(());
    }
    Err(CompileError::FrontEnd(render_app_diags(loaded, &diags)))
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

/// Build the five project-global type-check tables over *every* closure page,
/// folding the coherence / trait / field-rule diagnostics into `diags`. The
/// closure form of [`super::build_tables`]: same cascade, an N-page iterator
/// instead of one. Each builder is re-fed a fresh page iterator (the pages are
/// borrowed, so re-iterating is free).
fn build_closure_tables(
    pages: &[(&SyntaxNode, &str, ModuleId)],
    project: &ProjectModuleTable,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> Tables {
    let page_iter = || {
        pages
            .iter()
            .map(|&(tree, src, module)| ParsedModule { tree, src, module })
    };
    let signatures = lift_signatures(page_iter(), project, interner);
    let (coherence, coherence_diags) = build_coherence_table(page_iter(), project, interner);
    diags.extend(coherence_diags);
    let (trait_methods, trait_diags) = build_trait_methods(page_iter(), project, interner);
    diags.extend(trait_diags);
    let field_types = build_field_types(page_iter(), project, interner);
    diags.extend(check_field_rules(
        page_iter(),
        project,
        &coherence,
        &field_types,
        interner,
    ));
    let payload_types = build_payload_types(page_iter(), project, interner);
    Tables {
        signatures,
        coherence,
        trait_methods,
        field_types,
        payload_types,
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
        for node in child_nodes(&f.tree) {
            let Some(fn_decl) = fn_to_check(node, surface) else {
                continue;
            };
            check_one_body(fn_decl, &f.src, scope, &resolved, tables, interner, diags);
        }
    }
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
        &tables.field_types,
        &tables.payload_types,
        src,
        scope,
        interner,
        diags,
    );
}

/// Render each app-owned diagnostic against its own file path (spans index each
/// file's own text, so the path is the per-diagnostic render key). Only reached
/// with a non-empty, already app-filtered list.
fn render_app_diags(loaded: &LoadedProject, diags: &[Diagnostic]) -> String {
    let mut out = String::new();
    for diag in diags {
        let path = loaded
            .path_of(diag.span.file)
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        out.push_str(&render_diag(diag, &path));
    }
    out
}
