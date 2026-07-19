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
use ck_hir::{EffectId, Interner, ItemRef, LocalId, ModuleId};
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
    seam: SeamFacts,
) -> Result<Vec<LoweredTest<'a>>, CompileError> {
    let mut out = Vec::new();
    // One LC6 stamp registry for the whole test compile: tests share user fns
    // (P2.6 shared emission), so a generic instantiation two tests reach must
    // be the same stamp — never a per-test duplicate.
    let mut mono = super::mono::MonoTable::new();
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
                (&mut mono, seam),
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
    let sids = (interner.string_id(), interner.empty_string_id());
    let floor = lower_test_floor(&hir, &types, &f.src, seam, sids, interner)?;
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
    // LC6: the test entry body threads no stamps yet (a generic call in a
    // `test fn` body is an honest discovery error); discovered callees still
    // stamp through the compile-wide registry.
    let user_fns = collect_user_fns(&floor, &cx, interner, mono, Vec::new())?;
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

/// Lower one `test fn` body to Floor IR with the caller's seam facts: inert
/// (all defaults — exactly `lower_body`) only in pre-armed probes, armed on the
/// FS-test freestanding path. Other driver-settled tables stay empty, as the
/// test path always lowered.
fn lower_test_floor(
    hir: &ck_hir::Body,
    types: &ck_types::TypeckResults,
    src: &str,
    seam: SeamFacts,
    string_ids: (Option<ck_hir::TypeId>, Option<ck_hir::TypeId>),
    interner: &Interner,
) -> Result<floor_ir::Body, CompileError> {
    // Operators B2 / debt #35: arm the resolved-method table so an operator
    // (now a `MethodCall`) or trait call in a `test fn` body — e.g. a `String`
    // `==` / `++` — rewrites to its `(ImplId, method) → FnId` `Call`.
    let method_impls = crate::compile::mono::method_impls_for_body(hir, types, interner);
    ck_lower::lower_body_full(
        hir,
        types,
        src,
        ck_lower::ListMethods::default(),
        &[],
        &ck_lower::VariantFacts::default(),
        &ck_lower::layout::RecordLayouts::default(),
        // Values V4: the test body may `String`-concat, so thread the ids.
        string_ids,
        &ck_lower::GenericStamps::default(),
        &method_impls,
        &ck_lower::RaiseFacts::default(),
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
