//! `test fn` discovery + lowering — the driver half of test execution
//! (`docs/testing.md`).
//!
//! Split out of [`super`] (the compile root) to keep it under the file-LoC cap
//! (R3). Where the entry-emit paths lower a `fn main`, this discovers every
//! top-level `test fn` in the app-owned modules, lowers each body (reusing the
//! S1 user-fn machinery), and hands the set to [`super::testfloor`], which
//! synthesizes the entry and emits one test object.
//!
//! **Discovery is by declaration KIND, never by name.** A test is a CST
//! [`TestDecl`] — `DeclHead::Test` — exactly as a program entry is a `fn main`
//! declaration. Nothing here matches a module or function *name*; the only
//! by-name lookups in the whole test path are the floor-unit seam
//! ([`super::testfloor`]'s `Test`/`Assert` wiring), the same shape
//! `compile::arena` uses for `Arena::{alloc, install}`.
//!
//! It reuses the compile root's private closure machinery via `super::` —
//! `analyze_closure` / `ClosureAnalysis` / `user_fn_refs` /
//! `render_closure_diagnostics` — so no analysis logic is duplicated.
//!
//! **Shared emission.** Every `test fn` in the app compiles into *one* object.
//! A user fn (`greet`) called by several tests must be emitted *once* — else
//! two tests re-emit the same `ck_user_fn_<id>` symbol and Cranelift rejects
//! the object. So this module collects the **deduped union** of every reachable
//! user fn and builds **one merged dispatch** over all bodies. Only the
//! per-test behavior fn stays per test.
//!
//! **Effect mocks are NOT part of this slice.** `test { }` bundling died with
//! the Rust actor/test back-end; every test compiles with an empty mock set, so
//! a `test fn` that names an effect parameter reaches dispatch with no
//! pre-binding and resolves (or fails) exactly as a program body would.

use std::collections::HashSet;
use std::path::Path;

use ck_codegen::{OpDispatch, UserFn};
use ck_hir::{Interner, ItemRef, ModuleId, ModuleScope};
use ck_load::{LoadedFile, LoadedProject};
use ck_lower::floor_ir;
use ck_resolve::{ResolvedModule, lower_body, resolve_module_bodies};
use ck_syntax::{DeclHead, TestDecl, child_nodes};

use super::{
    ClosureAnalysis, CompileError, SeamFacts, Tables, render_closure_diagnostics, user_fn_refs,
};
use crate::user_fns::{DiscoveryCx, LoweredUserFn, collect_user_fns};

/// Compile the app's **`test fn`s** rooted at `app_root` (app + injected
/// `stdlib_root`) to a single test-binary object. Where
/// [`super::compile_project_object`] emits the entry `fn main`, this discovers
/// every top-level `test fn` in the app-owned modules, lowers each body, and
/// emits a binary whose `ck_entry` runs them through the CkLang test floor —
/// each emitting `TestStarted` / `TestPassed`|`TestFailed` onto the meta
/// stream, which the harness reconciles.
///
/// # Errors
/// [`CompileError::FrontEnd`] if any app-owned module raises a front-end
/// diagnostic; [`CompileError::NoMain`] if the app declares no `test fn`;
/// [`CompileError::Lowering`] / [`CompileError::Codegen`] if a test body is
/// outside this slice's frame.
pub fn compile_tests_object(
    app_root: &Path,
    stdlib_root: &Path,
    opt: ck_codegen::BackendOpt,
) -> Result<Vec<u8>, CompileError> {
    // The same matcher-lexed closure the run path builds (`plan_literals` §5):
    // a claimed literal must lex to a `TypedLit` token in a test body exactly
    // as it does in `fn main`, or the two paths disagree about the source.
    let (harness, claims, stdlib_files) =
        crate::matcher_eval::build_matcher_and_claims(stdlib_root);
    let matcher = crate::literal_lex::ClaimMatcher::new(&claims, &harness);
    // `TESTS`: a test binary boots the run's own declared instances
    // (the stdlib's `instances`, owner rulings #41/#43) through `TestBootstrap.ck`.
    let mut load = crate::load::closure_load_resumed(
        app_root,
        stdlib_root,
        &matcher,
        stdlib_files,
        crate::load::Files::TESTS,
    );
    matcher.add_fold_overflow_refusals(&mut load.diagnostics, &load.loaded, app_root);
    if let Some(rendered) = render_closure_diagnostics(&load) {
        return Err(CompileError::FrontEnd(rendered));
    }
    let loaded = load.loaded;
    // FS5.2 — the recursion-safety rule holds inside a test binary too: a call
    // cycle must declare its `rec<N>` bound (E0901).
    if let Some(rendered) = super::recursion::analyze_loaded_recursion(&loaded, app_root).rendered {
        return Err(CompileError::FrontEnd(rendered));
    }
    super::testfloor::compile_tests_freestanding(&loaded, app_root, opt)
}

/// One top-level `test fn` lowered to owned codegen artifacts: its display
/// name, the lowered Floor IR body, the source text its spans index into
/// (borrowed from the loaded closure), and the **transitive** user-fn callees
/// of the body. A [`ck_codegen::TestFn`] borrows from this; the shared dispatch
/// and user-fn union are assembled separately.
pub(super) struct LoweredTest<'a> {
    /// The test's display name — the `test fn`'s own name, as written.
    pub(super) name: String,
    /// The lowered Floor IR of the test's block body.
    pub(super) floor: floor_ir::Body,
    /// The body's source text (span-keyed literal recovery at emit).
    pub(super) src: &'a str,
    /// The user-fn callees of this test body. Deduped with every other test's
    /// into the shared union at emit time.
    pub(super) user_fns: Vec<LoweredUserFn<'a>>,
}

/// Discover and lower every top-level `test fn` in the app-owned modules of the
/// loaded closure. Each file is resolved once; each `test fn` body is lowered
/// and its user-fn callees discovered. The injected stdlib's own modules are
/// skipped — the tests are the app's.
///
/// `stamping` is the seam facts plus the ONE LC6 stamp registry for the whole
/// test compile — the registry is threaded in (not created here) so the SAME
/// table survives into [`super::testfloor`]'s cross-module emit, where a
/// `test fn`'s entry-minted cross-module stamp (`Alloc::write::<u8>`) is
/// lowered through `stamp_origin` (the `fn main` discipline: one `mono` from
/// lowering through emission).
pub(super) fn lower_all_tests<'a>(
    loaded: &'a LoadedProject,
    app_root: &Path,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    interner: &mut Interner,
    stamping: (SeamFacts, &mut super::mono::MonoTable),
) -> Result<Vec<LoweredTest<'a>>, CompileError> {
    let (seam, mono) = stamping;
    let mut out = Vec::new();
    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        let Some(module_id) = f
            .module_name()
            .and_then(|m| analysis.linked.modules.module(interner.intern(m)))
        else {
            continue;
        };
        let Some(scope) = analysis.linked.modules.scope(module_id) else {
            continue;
        };
        let resolved = resolve_module_bodies(
            &f.tree,
            &f.src,
            scope,
            &analysis.linked.modules,
            &analysis.effects,
            interner,
        );
        // BY KIND: a `test fn` is a `DeclHead::Test` node, full stop.
        for node in child_nodes(&f.tree) {
            let Some(DeclHead::Test(td)) = DeclHead::from_node(node) else {
                continue;
            };
            if let Some(test) = lower_one_test(
                td,
                f,
                module_id,
                (analysis, &resolved, tables),
                interner,
                (mono, seam),
            )? {
                out.push(test);
            }
        }
    }
    Ok(out)
}

/// Lower one `test fn` declaration to a [`LoweredTest`], or `Ok(None)` if it is
/// malformed / unresolved (already diagnosed by the front end). Lowers the
/// body and discovers its user-fn callees; dispatch is deferred to the one
/// merged pass.
fn lower_one_test<'a>(
    td: TestDecl<'_>,
    f: &'a LoadedFile,
    module_id: ModuleId,
    resolution: (&ClosureAnalysis, &ResolvedModule, &Tables),
    interner: &mut Interner,
    stamping: (&mut super::mono::MonoTable, SeamFacts),
) -> Result<Option<LoweredTest<'a>>, CompileError> {
    let (mono, seam) = stamping;
    let (analysis, resolved, tables) = resolution;
    let Some(inner) = td.inner_fn() else {
        return Ok(None);
    };
    let Some(name_tok) = inner.name() else {
        return Ok(None);
    };
    let name = name_tok.text(&f.src).to_owned();
    let sym = interner.intern(&name);
    let scope = analysis
        .linked
        .modules
        .scope(module_id)
        .expect("linked module has a scope");
    let Some(ItemRef::Fn(fn_id)) = scope.lookup(sym).map(|e| e.item) else {
        return Ok(None);
    };
    let Some(&body_idx) = resolved.bodies_by_fn.get(&fn_id) else {
        return Ok(None);
    };
    let Some(body_node) = inner.body() else {
        return Ok(None);
    };
    let hir = lower_body(body_node, &resolved.bodies[body_idx], &f.src, interner);
    // LC1: lower the test body with its real `TypeckResults`, re-checked
    // against the project-global tables (the `Surface::Tests` gate already
    // surfaced any diagnostic).
    let mut types = super::typecheck::fn_body_types(
        inner,
        &hir,
        &resolved.bodies[body_idx],
        fn_id,
        tables,
        &f.src,
        scope,
        interner,
    );
    let (floor, user_fns) = lower_test_body_and_discover(
        (&hir, &mut types),
        (f, scope, resolved),
        tables,
        analysis,
        seam,
        (interner, mono),
    )?;
    Ok(Some(LoweredTest {
        name,
        floor,
        src: &f.src,
        user_fns,
    }))
}

/// Lower the `test fn` entry body to Floor IR AND discover its transitive
/// user-fn callees — the `fn main` entry sequence run for a test body
/// ([`super::fn_main`]'s `lower_main_floor` + `discover_main_user_fns`), so a
/// `test fn` rides ONE generic-discovery/stamping mechanism:
///
/// 1. **LC6 stamps** — enumerate the entry body's own generic call sites
///    (`stamps_for_body`, `None` stamp context), minting a stamp per
///    `(fn, type-args)` through the compile-wide registry and retargeting each
///    callee; a `test fn`'s `Alloc::write::<u8>` stamps like any fn-main call.
/// 2. **settle the turbofish-pinned qualified trait calls** — the §2a actor
///    lifecycle entry (`Actor::start::<Widget::Widget>()`,
///    `Spawn::spawn::<Widget::Widget>(sup)`), through the SAME span-keyed
///    retarget channel and the SAME coherence law `fn main` uses
///    (`super::fn_main`'s `lower_main_floor`, `super::cross_module`). Without
///    it a pinned trait call in a `test fn` stayed an unresolved callee and
///    died in codegen as `Unsupported` — the test entry could not reach the
///    actor substrate at all, while the identical source in `fn main` ran.
///    Nothing test-specific dispatches here: the driver settles, the pass
///    retargets, coherence decides.
/// 3. **lower** the body with those stamps + the fn-main fact set
///    ([`lower_test_floor`]).
/// 4. **discover** the transitive user-fn callees, the entry's minted stamps
///    seeding the walk (`collect_user_fns`) — a cross-module stamp rides
///    `floor` as a `Ref` for the cross-module emit to lower via `stamp_origin`.
fn lower_test_body_and_discover<'a>(
    body: (&ck_hir::Body, &mut ck_types::TypeckResults),
    entry: (&'a LoadedFile, &ModuleScope, &ResolvedModule),
    tables: &Tables,
    analysis: &ClosureAnalysis,
    seam: SeamFacts,
    io: (&mut Interner, &mut super::mono::MonoTable),
) -> Result<(floor_ir::Body, Vec<LoweredUserFn<'a>>), CompileError> {
    let (hir, types) = body;
    let (f, scope, resolved) = entry;
    let (interner, mono) = io;
    let mut pending = Vec::new();
    let mut stamps = super::mono::stamps_for_body(
        hir,
        types,
        &analysis.intrinsics,
        interner,
        mono,
        &mut pending,
        None,
    )?;
    // The §2a actor-lifecycle entry, identical to `fn main`'s: a pinned trait
    // call settles to its coherence-selected impl method.
    super::mono::settle_pinned_trait_calls(
        hir,
        &f.tree,
        &f.src,
        scope,
        tables,
        interner,
        (&mut stamps, types),
    );
    let floor = lower_test_floor(
        (hir, types, &stamps),
        (f, scope, resolved),
        tables,
        analysis,
        seam,
        interner,
    )?;
    let cx = DiscoveryCx {
        tree: &f.tree,
        src: &f.src,
        scope,
        resolved,
        intrinsics: &analysis.intrinsics,
        tables,
        seam,
        consts: &analysis.consts,
        may_raise: &analysis.may_raise,
        file: f,
    };
    // The entry's minted stamps seed the walk; discovered callees stamp their
    // own generic calls through the same compile-wide registry.
    let user_fns = collect_user_fns(&floor, &cx, interner, mono, pending)?;
    Ok((floor, user_fns))
}

/// Lower one `test fn` body to Floor IR under the SAME entry-body facts a
/// `fn main` body lowers with ([`super::fn_main`]'s `lower_main_floor`) — a
/// test binary is not a special binary, so its entry body must not lower over a
/// divergent, thinner fact set: LC6 stamps, FC-a/FC-b record ABI layouts,
/// LC2/LC5 variant facts, LC10 raise facts closed over the closure-global
/// may-raise set, and the T-1b resolved-method table (so an operator in a test
/// body rewrites to its coherence-settled impl `Call`). Binder names come from
/// the resolver so a record destructure `let` lowers (R2c).
///
/// The seam facts are armed on the test path — `Test.ck`'s four cell forms
/// desugar here (`ck_lower::TestFacts`).
fn lower_test_floor(
    body: (
        &ck_hir::Body,
        &ck_types::TypeckResults,
        &ck_lower::GenericStamps,
    ),
    entry: (&LoadedFile, &ModuleScope, &ResolvedModule),
    tables: &Tables,
    analysis: &ClosureAnalysis,
    seam: SeamFacts,
    interner: &mut Interner,
) -> Result<floor_ir::Body, CompileError> {
    let (hir, types, stamps) = body;
    let (f, scope, resolved) = entry;
    let sids = (interner.string_id(), interner.list_id());
    let variant_facts = super::maps::build_variant_facts(
        &f.tree,
        &f.src,
        scope,
        hir,
        interner,
        &tables.payload_types,
        &tables.field_types,
    );
    let raise_facts = super::raise::build_raise_facts(
        interner,
        &tables.field_types,
        resolved,
        &analysis.may_raise,
    );
    let record_layouts = super::record_abi::build_abi_layouts(interner, tables);
    let method_impls = super::mono::method_impls_for_body(hir, types, interner, tables);
    ck_lower::lower_body_full(
        hir,
        types,
        &f.src,
        ck_lower::ListMethods::default(),
        &[],
        &variant_facts,
        &record_layouts,
        sids,
        stamps,
        &method_impls,
        &analysis.consts,
        &raise_facts,
        seam.arena,
        seam.bounds,
        // A `test fn` is never a §2a-generated `impl Actor<T>` body — no seats.
        &ck_lower::SeatFacts::default(),
        // The hoisted test entry has no user declaration of its own, so the
        // body's root span stands in for `fn_site` (`TrailFacts::fn_site`).
        ck_lower::TrailFacts::for_body(seam.trail_capacity, None),
    )
    .map_err(CompileError::Lowering)
}

/// The deduped union of every user function to emit into the one object: each
/// test's callees, deduped by `FnId` across tests. A function reachable from
/// several tests is borrowed once, so codegen declares + defines it a single
/// time.
pub(super) fn union_user_fns<'a>(lowered: &'a [LoweredTest<'a>]) -> Vec<UserFn<'a>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for lt in lowered {
        for uf in user_fn_refs(&lt.user_fns) {
            if seen.insert(uf.fn_id) {
                out.push(uf);
            }
        }
    }
    out
}

/// Build the compile-time DI dispatch **once** over every test body, every
/// deduped user-fn body, and every cross-module FLOOR body. One merged dispatch
/// is correct because the bindings are consistent across bodies: an interface
/// op resolves to its sole provider `fn` for every test alike. There are no
/// mocks in this slice, so the pre-binding map is empty and DI runs with an
/// empty config — a test's interface op dispatches exactly as a program body's
/// does.
///
/// The floor bodies are the third input for the reason `fn_main` already scans
/// its cross-module direct callees (`compile::fn_main::lower_support_fns`):
/// lowering PRESERVES `Op` refs, so an interface call written in a stdlib page
/// — `Assert.ck`'s sink reaching the run's verdict aggregator — is exactly as
/// much a dispatch site as one written in a test body. Scanning only the test
/// bodies left those refs unresolved and codegen refused them
/// (`unsupported Floor IR form`), which is not a law: it was one path's scan
/// being narrower than the other's.
pub(super) fn merged_dispatch(
    lowered: &[LoweredTest<'_>],
    user_fns: (&[UserFn<'_>], &[UserFn<'_>]),
    analysis: &ClosureAnalysis,
    loaded: &LoadedProject,
    interner: &Interner,
) -> Result<OpDispatch, CompileError> {
    let (user_fns, floor_fns) = user_fns;
    let no_mocks = std::collections::HashMap::new();
    let mut bodies: Vec<&floor_ir::Body> =
        Vec::with_capacity(lowered.len() + user_fns.len() + floor_fns.len());
    bodies.extend(lowered.iter().map(|lt| &lt.floor));
    bodies.extend(user_fns.iter().map(|u| u.body));
    bodies.extend(floor_fns.iter().map(|u| u.body));
    let (dispatch, diags) = crate::dispatch::build_op_dispatch(
        &bodies,
        &analysis.providers,
        &analysis.instances,
        &crate::config::EnvConfig::default(),
        interner,
        &analysis.lowered,
        &no_mocks,
    );
    if !diags.is_empty() {
        // Test bodies span the closure's files, so each diagnostic renders
        // against its own file via the span's `FileId`.
        return Err(CompileError::FrontEnd(crate::load::render_loaded_diags(
            loaded, &diags,
        )));
    }
    Ok(dispatch)
}
