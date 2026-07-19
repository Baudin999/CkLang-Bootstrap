//! `test fn` discovery + lowering — the driver half of test execution (P2.1).
//!
//! Split out of [`super`] (the compile root) to keep it under the file-LoC cap
//! (R3). Where the entry-emit paths lower an actor `spawn` / `fn main`, this
//! discovers every top-level `test fn` in the app-owned modules, lowers each
//! body (reusing the S1 user-fn machinery), and emits one test binary — since
//! FS8 always the freestanding CkLang test floor ([`super::testfloor`],
//! `Test.ck` runs each test; the libc `ck_rt_run_test` twin died with the
//! `ck_rt` crate).
//!
//! It reuses the compile root's private closure machinery via `super::` —
//! `analyze_closure` / `ClosureAnalysis` / `user_fn_refs` / `render_all` /
//! `render_closure_diagnostics` — so no analysis logic is duplicated. Its one
//! addition over the production paths is E2's mock-aware dispatch: an effect a
//! `test fn` names as a parameter routes its ops to the effect's bundled
//! `test { }` mock (see [`super::mock`]) instead of a production provider.
//!
//! **Shared emission (P2.6).** Every `test fn` in the app compiles into *one*
//! object. A user fn (`greet`) called by several tests, or a mock op (`Log::info`)
//! several tests dispatch to, must be emitted *once* — else two tests re-emit the
//! same `ck_user_fn_<id>` / `ck_mock_state_<id>` symbol and Cranelift rejects the
//! object. So this module lowers each effect's mock **once** (per effect, shared),
//! collects the **deduped union** of every reachable user + mock op fn, builds
//! **one merged dispatch** over all bodies, and lays out **one region per effect**
//! (re-inited at each test's sequential entry — fresh state per invocation). Only
//! the per-test behavior fn and its projecting param locals stay per test.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use ck_codegen::{MockField, MockStateInput, OpDispatch, TestMock, UserFn};
use ck_hir::{EffectId, Interner, ItemRef, LocalId, ModuleId, ModuleScope};
use ck_load::{LoadedFile, LoadedProject};
use ck_lower::floor_ir;
use ck_resolve::{ResolvedModule, lower_body, resolve_module_bodies};
use ck_syntax::{DeclHead, FnDecl, TestDecl, child_nodes};

use super::mock::SharedMock;
use super::{
    ClosureAnalysis, CompileError, SeamFacts, Tables, render_closure_diagnostics, user_fn_refs,
};
use crate::user_fns::{DiscoveryCx, LoweredUserFn, collect_user_fns};

/// The bundled mocks resolved once per effect and shared by every `test fn` that
/// names the effect (P2.6): an [`EffectId`] maps to `Some` shared mock, or `None`
/// once an effect with no bundled `test { }` block has been checked (so it is not
/// re-inspected). Keyed lazily as tests are lowered.
pub(super) type MockCache<'a> = HashMap<EffectId, Option<SharedMock<'a>>>;

/// Compile the app's **`test fn`s** (P2.1) rooted at `app_root` (app + injected
/// `stdlib_root`) to a single test-binary object. Where
/// [`super::compile_project_object`] emits the entry actor / `fn main`, this
/// discovers every top-level `test fn` in the app-owned modules, lowers each
/// body, and emits a binary whose `main` runs them through the floor's
/// `ck_rt_run_test` — each emitting `TestStarted` / `AssertEvaluated` /
/// `TestPassed`|`TestFailed` onto the meta stream, which the harness reconciles.
///
/// # Errors
/// [`CompileError::FrontEnd`] if any app-owned module raises a front-end
/// diagnostic; [`CompileError::NoMain`] if the app declares no `test fn`;
/// [`CompileError::Codegen`] if a test body is outside this slice's frame.
pub fn compile_tests_object(
    app_root: &Path,
    stdlib_root: &Path,
    opt: ck_codegen::BackendOpt,
) -> Result<Vec<u8>, CompileError> {
    let crate::load::ClosureLoad {
        loaded,
        diagnostics,
    } = crate::load::closure_load(app_root, stdlib_root);
    if let Some(rendered) = render_closure_diagnostics(&diagnostics) {
        return Err(CompileError::FrontEnd(rendered));
    }
    // FS8: one path — the freestanding CkLang test floor. A closure missing
    // the floor units is an honest compile error inside.
    super::testfloor::compile_tests_freestanding(&loaded, app_root, opt)
}

/// One top-level `test fn` lowered to owned codegen artifacts: its display name,
/// the lowered Floor IR body, the source text its spans index into (borrowed from
/// the loaded closure), the **ordinary** transitive user-fn callees (mock op fns
/// live in the shared [`MockCache`], not here), and the effects it names as
/// parameters whose bundled mock routes its ops. A [`TestFn`] borrows from this;
/// the shared dispatch + user-fn union + region inputs are assembled separately.
pub(super) struct LoweredTest<'a> {
    pub(super) name: String,
    pub(super) floor: floor_ir::Body,
    pub(super) src: &'a str,
    /// The ordinary (module-declared) user-fn callees of this test body. Deduped
    /// with every other test's into the shared union at emit time.
    pub(super) user_fns: Vec<LoweredUserFn<'a>>,
    /// The effects this test names as parameters whose bundled mock is in the
    /// cache, each with the test's own parameter [`LocalId`]. Drives the per-test
    /// region init + `s.field` projection (for effects with a `state { }` block).
    pub(super) mock_uses: Vec<(EffectId, LocalId)>,
}

/// Discover and lower every top-level `test fn` in the app-owned modules of the
/// loaded closure, populating the shared [`MockCache`] as effects are named. Each
/// file is resolved once; each `test fn` body is lowered and its ordinary user-fn
/// callees discovered. The injected stdlib's own modules are skipped — the tests
/// are the app's.
pub(super) fn lower_all_tests<'a>(
    loaded: &'a LoadedProject,
    app_root: &Path,
    analysis: &ClosureAnalysis,
    tables: &Tables,
    mocks: &mut MockCache<'a>,
    interner: &mut Interner,
    // The seam facts plus the ONE LC6 stamp registry for the whole test compile
    // — the registry is threaded in (not created here) so the SAME table survives
    // into [`super::testfloor`]'s cross-module emit, where a `test fn`'s
    // entry-minted cross-module stamp (`Alloc::write::<u8>`) is lowered through
    // `stamp_origin` (the `fn main` discipline: one `mono` from lowering through
    // emission).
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
        for node in child_nodes(&f.tree) {
            let Some(DeclHead::Test(td)) = DeclHead::from_node(node) else {
                continue;
            };
            if let Some(test) = lower_one_test(
                td,
                f,
                module_id,
                (loaded, analysis),
                (&resolved, tables),
                mocks,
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
/// malformed / unresolved (already diagnosed by the front-end). Lowers the body,
/// discovers its ordinary user-fn callees, records the effects it mocks (lowering
/// each effect's mock into the shared cache on first sight), and defers dispatch
/// to the one merged pass.
#[allow(clippy::too_many_arguments)] // irreducible: the decl, its file, module, the (loaded closure, analysis) pair (to find effect mocks, E2), the (resolved bodies, project tables) pair, the shared mock cache, the interner, and the (compile-wide LC6 stamp registry, seam facts) pair.
fn lower_one_test<'a>(
    td: TestDecl<'_>,
    f: &'a LoadedFile,
    module_id: ModuleId,
    closure: (&'a LoadedProject, &ClosureAnalysis),
    resolution: (&ResolvedModule, &Tables),
    mocks: &mut MockCache<'a>,
    interner: &mut Interner,
    stamping: (&mut super::mono::MonoTable, SeamFacts),
) -> Result<Option<LoweredTest<'a>>, CompileError> {
    let (mono, seam) = stamping;
    let (loaded, analysis) = closure;
    let (resolved, tables) = resolution;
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
    // LC1: lower the test body with its real `TypeckResults`, re-checked against
    // the project-global tables (the `Surface::Tests` gate already surfaced any
    // diagnostic).
    let types = super::typecheck::fn_body_types(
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
        (&hir, &types),
        (f, scope, resolved, body_idx),
        tables,
        analysis,
        seam,
        (interner, mono),
    )?;
    // E2 / P2.6: the effects this test names as parameters. Each effect's bundled
    // `test { }` mock is lowered ONCE into the shared cache (stable FnIds), so
    // several tests mocking it share one emission + one op→fn binding.
    let mock_uses = collect_mock_uses(inner, &f.src, (loaded, analysis), mocks, interner, tables)?;
    Ok(Some(LoweredTest {
        name,
        floor,
        src: &f.src,
        user_fns,
        mock_uses,
    }))
}

/// Lower the `test fn` entry body to Floor IR AND discover its transitive
/// ordinary user-fn callees — the `fn main` entry sequence run for a test body
/// ([`super::fn_main`]'s `lower_main_floor` + `discover_main_user_fns`), shared
/// so a `test fn` rides ONE generic-discovery/stamping mechanism:
///
/// 1. **LC6 stamps** — enumerate the entry body's own generic call sites
///    (`stamps_for_body`, `None` stamp context), minting a stamp per
///    `(fn, type-args)` through the compile-wide registry and retargeting each
///    callee; a `test fn`'s `Alloc::write::<u8>` stamps like any fn-main call.
/// 2. **lower** the body with those stamps + the full fn-main fact set
///    ([`lower_test_floor`]).
/// 3. **discover** the transitive user-fn callees, the entry's minted stamps
///    seeding the walk (`collect_user_fns`) — a cross-module stamp
///    (`Alloc::write::<u8>`) rides `floor` as a `Ref` for the cross-module emit
///    to lower via `stamp_origin`.
///
/// `body` is the `(HIR, TypeckResults)` pair; `entry` the `(file, scope,
/// resolved module, body index)` context; `io` the `(interner, shared LC6
/// registry)` pair.
fn lower_test_body_and_discover<'a>(
    body: (&ck_hir::Body, &ck_types::TypeckResults),
    entry: (&'a LoadedFile, &ModuleScope, &ResolvedModule, usize),
    tables: &Tables,
    analysis: &ClosureAnalysis,
    seam: SeamFacts,
    io: (&mut Interner, &mut super::mono::MonoTable),
) -> Result<(floor_ir::Body, Vec<LoweredUserFn<'a>>), CompileError> {
    let (hir, types) = body;
    let (f, scope, resolved, body_idx) = entry;
    let (interner, mono) = io;
    let mut pending = Vec::new();
    let stamps = super::mono::stamps_for_body(
        hir,
        types,
        &analysis.intrinsics,
        interner,
        mono,
        &mut pending,
        None,
    )?;
    let floor = lower_test_floor(
        (hir, types, &stamps),
        (f, scope, resolved, body_idx),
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
        may_raise: &analysis.may_raise,
    };
    // The entry's minted stamps seed the walk; discovered callees stamp their
    // own generic calls through the same compile-wide registry.
    let user_fns = collect_user_fns(&floor, &cx, interner, mono, pending)?;
    Ok((floor, user_fns))
}

/// Lower one `test fn` body to Floor IR under the SAME entry-body facts a
/// `fn main` body lowers with ([`super::fn_main`]'s `lower_main_floor`) — a test
/// binary is not a special binary, so its entry body must not lower over a
/// divergent, thinner fact set. `body` is the `(HIR, TypeckResults, LC6 stamps)`
/// triple; `entry` is the `(file, scope, resolved module, body index)` context
/// the facts are built from. The facts, each built exactly as the fn-main path
/// builds them:
///
/// - **LC6** — the entry body's own generic call sites, retargeted to their
///   minted stamps (`stamps_for_body`), so `Alloc::write::<u8>` in a `test fn`
///   stamps like any fn-main generic call (was `GenericStamps::default()`).
/// - **FC-a/FC-b** — the shared record/mixed-union value-type ABI layouts, so a
///   `Region` returned by `Alloc::os_acquire` or passed by value crosses the
///   test body's call boundaries by the same law the callees repack under (was
///   `RecordLayouts::default()`).
/// - **LC2/LC5** — variant facts (arm tags + mixed layouts) from the HIR.
/// - **LC10** — raise facts, closed over the closure-global may-raise set.
/// - **T-1b** — the resolved-method table (Operators B2 / debt #35), so an
///   operator or trait call rewrites to its `(ImplId, method) → FnId` `Call`.
/// - **R2c** — binder names, so a record destructure `let` lowers.
///
/// The seam facts are armed on the FS-test freestanding path (inert only in a
/// pre-armed probe). Values V4: the `String` ids thread for a `String`-concat.
fn lower_test_floor(
    body: (
        &ck_hir::Body,
        &ck_types::TypeckResults,
        &ck_lower::GenericStamps,
    ),
    entry: (&LoadedFile, &ModuleScope, &ResolvedModule, usize),
    tables: &Tables,
    analysis: &ClosureAnalysis,
    seam: SeamFacts,
    interner: &mut Interner,
) -> Result<floor_ir::Body, CompileError> {
    let (hir, types, stamps) = body;
    let (f, scope, resolved, body_idx) = entry;
    let sids = (interner.string_id(), interner.empty_string_id());
    let variant_facts = super::maps::build_variant_facts(
        &f.tree,
        &f.src,
        scope,
        hir,
        interner,
        &tables.payload_types,
    );
    let raise_facts = super::raise::build_raise_facts(
        interner,
        &tables.field_types,
        resolved,
        &analysis.may_raise,
    );
    let record_layouts = super::record_abi::build_abi_layouts(interner, tables);
    let method_impls = crate::compile::mono::method_impls_for_body(hir, types, interner, tables);
    let binder_names = super::local_binder_names(&resolved.bodies[body_idx]);
    ck_lower::lower_body_full(
        hir,
        types,
        &f.src,
        ck_lower::ListMethods::default(),
        &binder_names,
        &variant_facts,
        &record_layouts,
        sids,
        stamps,
        &method_impls,
        &raise_facts,
        seam.arena,
        seam.supervisor,
        seam.test,
        seam.loops,
        &ck_lower::StateFacts::default(),
        seam.scheduler,
    )
    .map_err(|e| super::lowering_failed(&e))
}

/// Record the effects a `test fn` names as parameters whose bundled mock routes
/// its ops, lowering each effect's mock into the shared cache on first sight. An
/// effect with no `test { }` block is cached as `None` and dropped from the uses;
/// a mocked effect keeps its `(effect, param_local)` pair (the param local drives
/// its per-test region projection).
fn collect_mock_uses<'a>(
    inner: FnDecl<'_>,
    test_src: &str,
    closure: (&'a LoadedProject, &ClosureAnalysis),
    mocks: &mut MockCache<'a>,
    interner: &mut Interner,
    tables: &Tables,
) -> Result<Vec<(EffectId, LocalId)>, CompileError> {
    let (loaded, analysis) = closure;
    let mut uses = Vec::new();
    let mut seen = HashSet::new();
    for (effect, param_local) in super::mock::param_effects(inner, test_src, analysis, interner) {
        if !seen.insert(effect) {
            continue;
        }
        let cached = match mocks.entry(effect) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(slot) => {
                let shared = super::mock::lower_effect_mock_shared(
                    effect, loaded, analysis, interner, tables,
                )?;
                slot.insert(shared)
            }
        };
        if cached.is_some() {
            uses.push((effect, param_local));
        }
    }
    Ok(uses)
}

/// The deduped union of every user function to emit into the one object (P2.6):
/// each test's ordinary callees (deduped by `FnId` across tests) followed by
/// every shared mock op / `seed fn`. A function reachable from several tests is
/// borrowed once, so the codegen declares + defines it a single time.
pub(super) fn union_user_fns<'a>(
    lowered: &'a [LoweredTest<'a>],
    mocks: &'a MockCache<'a>,
) -> Vec<UserFn<'a>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for lt in lowered {
        for uf in user_fn_refs(&lt.user_fns) {
            if seen.insert(uf.fn_id) {
                out.push(uf);
            }
        }
    }
    for mock in mocks.values().flatten() {
        for uf in user_fn_refs(&mock.fns) {
            if seen.insert(uf.fn_id) {
                out.push(uf);
            }
        }
    }
    out
}

/// Build the compile-time DI dispatch **once** over every test body plus every
/// deduped user-fn body, pre-binding each mocked op to its shared mock fn (the
/// union of every effect's `OpId → FnId` bindings). One merged dispatch is correct
/// because the bindings are consistent across tests: a mock is lowered once per
/// effect, so `Log::info` resolves to the same fn for every test that mocks `Log`.
/// The test path routes effect-parameter ops through their bundled mock (E2), so
/// DI runs with an empty config — no production `config.{env}.ck` tie-break.
pub(super) fn merged_dispatch(
    lowered: &[LoweredTest<'_>],
    user_fns: &[UserFn<'_>],
    mocks: &MockCache<'_>,
    analysis: &ClosureAnalysis,
    loaded: &ck_load::LoadedProject,
    interner: &Interner,
) -> Result<OpDispatch, CompileError> {
    let mut bindings = HashMap::new();
    for mock in mocks.values().flatten() {
        for (&op, &fn_id) in &mock.bindings {
            bindings.insert(op, fn_id);
        }
    }
    let mut bodies: Vec<&floor_ir::Body> = Vec::with_capacity(lowered.len() + user_fns.len());
    bodies.extend(lowered.iter().map(|lt| &lt.floor));
    bodies.extend(user_fns.iter().map(|u| u.body));
    let (dispatch, diags) = crate::dispatch::build_op_dispatch(
        &bodies,
        &analysis.providers,
        &crate::config::EnvConfig::default(),
        interner,
        analysis.asserts,
        &bindings,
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

/// Assemble the shared codegen [`MockStateInput`]s — one per stateful mocked
/// effect (E3), borrowing each effect's owned initializer bodies. The region is
/// laid out once and shared by every test that mocks the effect (P2.6); a test
/// supplies its own projecting param local via [`test_mocks`].
pub(super) fn shared_mock_states<'a>(mocks: &'a MockCache<'a>) -> Vec<MockStateInput<'a>> {
    mocks
        .values()
        .flatten()
        .filter_map(|m| m.state.as_ref())
        .map(|s| MockStateInput {
            key: s.key,
            fields: s
                .fields
                .iter()
                .map(|f| MockField {
                    name: f.name,
                    init: &f.init,
                    src: f.src,
                    elem: f.elem.clone(),
                })
                .collect(),
            op_fns: s.op_fns.clone(),
            seed_fns: s.seed_fns.clone(),
        })
        .collect()
}

/// The stateful mocks one test names, as codegen [`TestMock`]s: each `(effect,
/// param_local)` whose shared mock carries a `state { }` region, paired to the
/// region key (the effect id). An effect whose mock is stateless contributes only
/// its dispatch binding (no per-test region), so it is dropped here.
pub(super) fn test_mocks(lt: &LoweredTest<'_>, mocks: &MockCache<'_>) -> Vec<TestMock> {
    lt.mock_uses
        .iter()
        .filter_map(|&(effect, param_local)| {
            let state = mocks.get(&effect)?.as_ref()?.state.as_ref()?;
            Some(TestMock {
                key: state.key,
                param_local,
            })
        })
        .collect()
}
