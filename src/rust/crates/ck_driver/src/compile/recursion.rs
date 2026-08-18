//! FS5.2 — the **recursion-safety + recursion-sizing** driver query.
//!
//! Ties the parser's `rec<N>` marker, the pure cycle analysis
//! ([`ck_types::analyze_recursion`]), and the recursion-aware arena sizing
//! ([`ck_types::deepest_chain_rec`]) to a real project closure:
//!
//! 1. resolve each **app-owned** module's bodies (name resolution — the *full*
//!    surface incl. `match`, so a self-call inside a match arm is seen even
//!    though `match` codegen — R2 — is not built yet; this deliberately does
//!    **not** go through Floor IR, which would miss the recursion);
//! 2. build the per-module function call graph — each `fn`'s direct callees are
//!    the `Item(Fn)` references its resolved body holds, restricted to fns
//!    declared in the same module (a cross-module cycle is already impossible: it
//!    would require a module dependency cycle, which the linker rejects as
//!    **E0601** — `ck_resolve::graph`);
//! 3. run [`ck_types::analyze_recursion`]: every cycle must contain a `rec<N>`
//!    fn (**E0901** otherwise), and a `rec<N>` on a non-recursive fn is
//!    **E0902**;
//! 4. size each fn's recursion-aware call stack (frame = its parameter slots,
//!    reserved once per activation; a `rec<N>` cycle reserves `frame × (N+1)`).
//!
//! # What "frame" means here (documented design point)
//!
//! The recursion term multiplies the **stack frame** — the slots a fresh
//! activation needs — which is what a re-entry duplicates. FS5.1's per-actor mem
//! query sizes the *arena-allocation* footprint of a body (records / lists /
//! concats); recursion instead reserves the activation record. We approximate it
//! by the fn's **parameter** slot sizes (`frame_layout` over the lifted signature).
//! Body-local `let` slots would add to it, but their types are not computed on
//! the run path (no `TypeckResults`), so counting only the manifest parameter
//! slots is the honest lower bound — never a fabricated number. `fib(n: Int)` has
//! one 8-byte parameter, so `fn rec<10> fib` sizes to `8 × 11 = 88` bytes.

use std::collections::BTreeMap;
use std::path::Path;

use ck_diag::Diagnostic;
use ck_hir::{FnId, Interner, ItemRef, Resolution};
use ck_resolve::resolve_module_bodies;
use ck_types::{
    CallGraph, InternerLayout, ParsedModule, RecGraph, TypeSize, build_field_types,
    build_payload_types, deepest_chain_rec, frame_layout, lift_signatures,
};

use crate::user_fns::fn_decls_by_id;

use super::{CompileError, analyze_closure, render_closure_diagnostics};

/// The recursion analysis of one app: the diagnostics (E0901 unbounded cycles,
/// E0902 spurious `rec`), a fully-rendered blob of them (for the run/check
/// enforcement path), and each top-level fn's recursion-aware call-stack size.
#[derive(Debug, Default)]
pub struct AppRecursion {
    /// Every recursion diagnostic raised over the app's modules.
    pub diagnostics: Vec<Diagnostic>,
    /// The diagnostics rendered against their source files, or `None` when clean
    /// — the shape [`super::compile_project_object`] gates on.
    pub rendered: Option<String>,
    /// Per top-level fn (by name): the recursion-aware deepest-call-chain
    /// call-stack size rooted at it. A `rec<N>` self-recursive fn sizes to
    /// `frame × (N+1)` here (e.g. `fib` → 88 bytes = 8 × 11).
    pub stack_sizes: BTreeMap<String, TypeSize>,
}

/// Analyze the recursion of the app rooted at `app_root` (with `stdlib_root`
/// injected so cross-module refs bind). See the module docs for the pipeline.
///
/// # Errors
/// [`CompileError::FrontEnd`] if the closure raises a front-end diagnostic (the
/// recursion check runs only on a front-end-clean closure, like the mem query).
pub fn analyze_app_recursion(
    app_root: &Path,
    stdlib_root: &Path,
    matcher: Option<&dyn ck_lex::LiteralMatcher>,
) -> Result<AppRecursion, CompileError> {
    // Load through the SAME exotic-literal matcher the compile uses (when one is
    // supplied), so an app carrying a claimed literal (`2026-07-20`) lexes to its
    // `TypedLit` token here too — never content-free into a spurious parse error
    // (slice 8d-i·b). The actor / mem-query paths pass `None` (their apps carry
    // no claimed literal).
    let load = match matcher {
        Some(m) => crate::load::closure_load_matched(app_root, stdlib_root, m),
        None => crate::load::closure_load(app_root, stdlib_root),
    };
    if let Some(rendered) = render_closure_diagnostics(&load) {
        return Err(CompileError::FrontEnd(rendered));
    }
    Ok(analyze_loaded_recursion(&load.loaded, app_root))
}

/// [`analyze_app_recursion`] over a closure the caller **already loaded** — the
/// form [`super::compile_project_object`] uses. The path-taking entry above
/// exists only to load a closure for a caller that has none; a caller holding a
/// front-end-clean [`ck_load::LoadedProject`] must use this one, or it pays a
/// second full read+lex+parse of the whole stdlib for ~0.3 ms of real analysis.
///
/// The closure is assumed front-end-clean (the caller gated it), so there is no
/// diagnostics arm and no [`CompileError`].
///
/// **The fresh [`Interner`] is deliberate, not an oversight.** Sharing the emit
/// path's interner would interleave this pass's interning with the emit's, and
/// `FnId` ordering is load-bearing downstream: `OpDispatch::provider_fns`
/// (`ck_codegen::resolution`) hands the cross-module fixpoint its seed targets
/// **sorted by `FnId`**, which fixes the order bodies are emitted in. A private
/// interner keeps this query a pure observer of the closure.
pub(super) fn analyze_loaded_recursion(
    loaded: &ck_load::LoadedProject,
    app_root: &Path,
) -> AppRecursion {
    let mut interner = Interner::new();
    // The recursion-safety analysis emits no object, so the backend level is
    // inert here — the validated default keeps it out of the signature.
    let analysis = analyze_closure(loaded, &mut interner, ck_codegen::BackendOpt::default());

    // The type-layout facts the frame walk reads, built over the WHOLE closure
    // and exactly ONCE — the same law `ckc sizes` and `--mem` build theirs
    // under. A per-page table reads every stdlib-declared type `Unknown`,
    // including the `(position, len)` representation `Types.ck` declares for
    // `String<size>` / `List<T, size>`, which is where those types' widths now
    // come from. Built here rather than per file so the cost is paid once.
    let pages: Vec<ParsedModule<'_>> =
        super::sizes::closure_pages(loaded, &analysis, &mut interner);
    let tables = LayoutTables {
        field_types: build_field_types(
            pages.iter().copied(),
            &analysis.linked.modules,
            &mut interner,
        ),
        payload_types: build_payload_types(
            pages.iter().copied(),
            &analysis.linked.modules,
            &mut interner,
        ),
        list_id: super::sizing::list_type_id(&interner),
    };

    let mut out = AppRecursion::default();
    let mut rendered = String::new();
    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        // Headers publish signatures, but contain no executable bodies. Recursion
        // belongs to the implementation declaration; analyzing the header as a
        // separate graph would turn every header-side `rec<N>` into E0902.
        if !matches!(f.kind, ck_load::LoadedKind::Module { is_header: false }) {
            continue;
        }
        let Some(module_id) = f
            .module_name()
            .and_then(|m| analysis.linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let file = analyze_file(f, module_id, &analysis, &tables, &mut interner);
        if !file.diagnostics.is_empty() {
            if !rendered.is_empty() {
                rendered.push('\n');
            }
            rendered.push_str(&super::render_all(
                &file.diagnostics,
                &crate::load::display_path(&f.path),
                &f.src,
            ));
        }
        out.diagnostics.extend(file.diagnostics);
        out.stack_sizes.extend(file.stack_sizes);
    }
    out.rendered = (!rendered.is_empty()).then_some(rendered);
    out
}

/// The closure-wide type-layout inputs every file's frame walk reads, built
/// once in [`analyze_loaded_recursion`]. Bundled rather than passed as three
/// parameters because they are only ever consumed together, by
/// [`InternerLayout`].
struct LayoutTables {
    field_types: ck_types::FieldTypeTable,
    payload_types: ck_types::PayloadTypeTable,
    list_id: Option<ck_hir::TypeId>,
}

/// One module file's recursion facts.
struct FileRecursion {
    diagnostics: Vec<Diagnostic>,
    stack_sizes: BTreeMap<String, TypeSize>,
}

/// A resolved top-level fn's recursion inputs.
struct FnEntry {
    name: String,
    /// The fn-name token span — the E0901 primary target.
    decl_span: ck_span::Span,
    /// The `rec` keyword span — the E0902 primary target (`None` for a plain fn).
    rec_span: Option<ck_span::Span>,
    depth: Option<u64>,
    /// This fn's parameter-slot frame footprint.
    frame: TypeSize,
    /// Its direct same-module fn callees, as indices into the entry list.
    callees: Vec<usize>,
}

/// Resolve `f`'s module, build its fn call graph, and produce its recursion
/// diagnostics + per-fn sizes.
fn analyze_file(
    f: &ck_load::LoadedFile,
    module_id: ck_hir::ModuleId,
    analysis: &super::ClosureAnalysis,
    tables: &LayoutTables,
    interner: &mut Interner,
) -> FileRecursion {
    let Some(scope) = analysis.linked.modules.scope(module_id) else {
        return FileRecursion {
            diagnostics: Vec::new(),
            stack_sizes: BTreeMap::new(),
        };
    };
    let resolved = resolve_module_bodies(
        &f.tree,
        &f.src,
        scope,
        &analysis.linked.modules,
        &analysis.effects,
        interner,
    );
    let signatures = lift_signatures(
        std::iter::once(ParsedModule {
            tree: &f.tree,
            src: &f.src,
            module: module_id,
        }),
        &analysis.linked.modules,
        interner,
    );

    let entries = build_fn_entries(f, scope, &resolved, &signatures, tables, interner);
    FileRecursion {
        diagnostics: build_diagnostics(&entries),
        stack_sizes: build_stack_sizes(&entries),
    }
}

/// Build the module's per-fn recursion inputs: each top-level fn's declared
/// depth, parameter-slot frame, and same-module callee indices. Split from
/// [`analyze_file`] to hold both under the R4 function-line-count cap. The
/// layout facts arrive as the closure-wide [`LayoutTables`]; building them per
/// page here would read every stdlib-declared type `Unknown`.
fn build_fn_entries(
    f: &ck_load::LoadedFile,
    scope: &ck_hir::ModuleScope,
    resolved: &ck_resolve::ResolvedModule,
    signatures: &ck_types::SignatureTable,
    tables: &LayoutTables,
    interner: &mut Interner,
) -> Vec<FnEntry> {
    // Assign each top-level fn a stable index (sorted by FnId for determinism).
    let decls = fn_decls_by_id(&f.tree, &f.src, scope, interner);
    let mut ids: Vec<FnId> = decls.keys().copied().collect();
    ids.sort_by_key(|id| id.0);
    let index_of: BTreeMap<FnId, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();

    // The immutable borrow the layout takes comes after every interning above.
    let layout = InternerLayout::new(
        interner,
        &tables.field_types,
        &tables.payload_types,
        tables.list_id,
    );
    ids.iter()
        .map(|id| {
            let decl = decls[id];
            let frame = signatures
                .fn_signature(*id)
                .map_or_else(TypeSize::default, |sig| {
                    frame_layout(&sig.params, &layout).size
                });
            FnEntry {
                name: decl
                    .name()
                    .map_or_else(String::new, |n| n.text(&f.src).to_owned()),
                decl_span: decl.name().map_or(f.tree.span, |n| n.span),
                rec_span: decl.rec_keyword_span(),
                depth: decl.recursion_depth(&f.src),
                frame,
                callees: same_module_callees(*id, resolved, &index_of),
            }
        })
        .collect()
}

/// The distinct `fn` callees of `fn_id`, as the [`FnId`]s the resolver produced
/// — **every** callee, including one declared in another module.
///
/// This is the one place a body's call edges are read. Whether an edge is then
/// *kept* is the caller's question, and the two callers answer it differently:
/// [`same_module_callees`] narrows to one module's own entry list, while the
/// size query indexes against the whole closure. Reading the resolutions twice,
/// once per policy, is how the cross-module edges came to be dropped in one
/// place and not the other.
pub(super) fn callee_fn_ids(fn_id: FnId, resolved: &ck_resolve::ResolvedModule) -> Vec<FnId> {
    let Some(&body_idx) = resolved.bodies_by_fn.get(&fn_id) else {
        return Vec::new();
    };
    let mut seen = std::collections::BTreeSet::new();
    for res in resolved.bodies[body_idx].resolutions.values() {
        if let Resolution::Item(ItemRef::Fn(callee)) = res {
            seen.insert(*callee);
        }
    }
    seen.into_iter().collect()
}

/// The distinct same-module `fn` callees of `fn_id` (indices into the entry
/// list). A callee the module does not declare is dropped, which is correct
/// HERE — the recursion graph is per-module by construction (E0901 reports a
/// cycle against one page's entry list) — and was the defect in the size
/// query, which is a whole-program question. See [`callee_fn_ids`].
pub(super) fn same_module_callees(
    fn_id: FnId,
    resolved: &ck_resolve::ResolvedModule,
    index_of: &BTreeMap<FnId, usize>,
) -> Vec<usize> {
    let mut seen = std::collections::BTreeSet::new();
    for callee in callee_fn_ids(fn_id, resolved) {
        if let Some(&idx) = index_of.get(&callee) {
            seen.insert(idx);
        }
    }
    seen.into_iter().collect()
}

/// Run [`ck_types::analyze_recursion`] over the entries and turn the report into
/// diagnostics: E0901 for each unbounded cycle, E0902 for each spurious `rec`.
fn build_diagnostics(entries: &[FnEntry]) -> Vec<Diagnostic> {
    let mut g = RecGraph::new();
    for e in entries {
        g.add_node(e.depth, e.callees.clone());
    }
    let report = ck_types::analyze_recursion(&g);

    let mut diags = Vec::new();
    for cycle in &report.unbounded_cycles {
        let names: Vec<&str> = cycle.iter().map(|&i| entries[i].name.as_str()).collect();
        let first = names[0];
        let path = format!("{} → {first}", names.join(" → "));
        let primary = entries[cycle[0]].decl_span;
        let mut d = Diagnostic::error(
            "E0901",
            format!(
                "unbounded recursion: the call cycle {path} declares no depth bound; \
                 add a `rec<N>` marker to one of its functions"
            ),
            primary,
        );
        for &i in cycle.iter().skip(1) {
            d = d.with_label(
                entries[i].decl_span,
                format!("`{}` is part of the same cycle", entries[i].name),
            );
        }
        diags.push(d);
    }
    for &i in &report.spurious_recs {
        let e = &entries[i];
        let span = e.rec_span.unwrap_or(e.decl_span);
        diags.push(Diagnostic::error(
            "E0902",
            format!(
                "`{}` declares a `rec<N>` recursion bound but is not recursive; \
                 remove the `rec<…>` marker",
                e.name
            ),
            span,
        ));
    }
    diags
}

/// Per-fn recursion-aware call-stack size: `deepest_chain_rec` rooted at each fn.
fn build_stack_sizes(entries: &[FnEntry]) -> BTreeMap<String, TypeSize> {
    let mut g = CallGraph::new();
    for e in entries {
        g.add_rec_node(e.frame.clone(), e.callees.clone(), e.depth);
    }
    entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.name.clone(), deepest_chain_rec(&g, i)))
        .collect()
}
