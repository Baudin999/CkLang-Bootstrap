//! `test fn` discovery + lowering — the driver half of test execution (P2.1).
//!
//! Split out of [`super`] (the compile root) to keep it under the file-LoC cap
//! (R3). Where the entry-emit paths lower an actor `spawn` / `fn main`, this
//! discovers every top-level `test fn` in the app-owned modules, lowers each
//! body (reusing the S1 user-fn machinery), and hands the lot to
//! [`ck_lower::codegen::emit_tests_object`], which emits one binary whose `main`
//! runs each test through the floor's `ck_rt_run_test`.
//!
//! It reuses the compile root's private closure machinery via `super::` —
//! `analyze_closure` / `ClosureAnalysis` / `user_fn_refs` / `render_all` /
//! `render_closure_diagnostics` — so no analysis logic is duplicated. Its one
//! addition over the production paths is E2's mock-aware dispatch: an effect a
//! `test fn` names as a parameter routes its ops to the effect's bundled
//! `test { }` mock (see [`super::mock`]) instead of a production provider.

use std::path::Path;

use ck_hir::{Interner, ItemRef, ModuleId};
use ck_load::{LoadedFile, LoadedProject};
use ck_lower::codegen::{MockField, MockStateInput, OpDispatch, TestFn, UserFn};
use ck_lower::floor_ir;
use ck_resolve::{ResolvedModule, lower_body, resolve_module_bodies};
use ck_syntax::{DeclHead, TestDecl, child_nodes};
use ck_types::{ParsedModule, SignatureTable, TypeckResults, lift_signatures};

use super::{
    ClosureAnalysis, CompileError, analyze_closure, render_closure_diagnostics, user_fn_refs,
};
use crate::user_fns::{DiscoveryCx, LoweredUserFn, collect_user_fns};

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
pub fn compile_tests_object(app_root: &Path, stdlib_root: &Path) -> Result<Vec<u8>, CompileError> {
    let crate::load::ClosureLoad {
        loaded,
        diagnostics,
    } = crate::load::closure_load(app_root, stdlib_root);
    if let Some(rendered) = render_closure_diagnostics(&diagnostics) {
        return Err(CompileError::FrontEnd(rendered));
    }
    let mut interner = Interner::new();
    let analysis = analyze_closure(&loaded, &mut interner);
    super::typecheck::typecheck_app_closure(
        &loaded,
        app_root,
        &analysis.linked,
        &analysis.effects,
        super::typecheck::Surface::Tests,
        &mut interner,
    )?;
    let lowered = lower_all_tests(&loaded, app_root, &analysis, &mut interner)?;
    if lowered.is_empty() {
        return Err(CompileError::NoMain(format!(
            "ckc: no `test fn` declared in the app at `{}` to run",
            app_root.display()
        )));
    }
    // The `UserFn` / `MockStateInput` borrow lists must outlive the `TestFn`s
    // that reference them, so materialize them first, then assemble the borrowing
    // `TestFn`s.
    let user_ref_lists: Vec<Vec<UserFn>> = lowered
        .iter()
        .map(|lt| user_fn_refs(&lt.user_fns))
        .collect();
    let mock_state_lists: Vec<Vec<MockStateInput>> = lowered
        .iter()
        .map(|lt| mock_state_inputs(&lt.mock_states))
        .collect();
    // The bare-variant discriminant map (P2.3), settled once off the interner
    // (N1 already registered every `data` type) and shared by every test.
    let variants = super::build_variant_tags(&interner);
    let tests: Vec<TestFn> = lowered
        .iter()
        .zip(&user_ref_lists)
        .zip(&mock_state_lists)
        .map(|((lt, user_fns), mock_states)| TestFn {
            name: &lt.name,
            body: &lt.floor,
            src: lt.src,
            intrinsics: &analysis.intrinsics,
            dispatch: &lt.dispatch,
            user_fns,
            asserts: analysis.asserts,
            variants: &variants,
            mock_states,
        })
        .collect();
    ck_lower::codegen::emit_tests_object(&tests)
        .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

/// One top-level `test fn` lowered to owned codegen artifacts: its display name,
/// the lowered Floor IR body, the source text its spans index into (borrowed from
/// the loaded closure), the transitive user-fn callees, and the compile-time DI
/// dispatch over them. A [`TestFn`] borrows from this.
struct LoweredTest<'a> {
    name: String,
    floor: floor_ir::Body,
    src: &'a str,
    user_fns: Vec<LoweredUserFn<'a>>,
    dispatch: OpDispatch,
    /// The mocked effects this test names whose bundled mock has an initialized
    /// `state { }` region (E3), owning the lowered field-initializer bodies the
    /// codegen `MockStateInput` borrows.
    mock_states: Vec<super::mock::MockStateData<'a>>,
}

/// Assemble the codegen [`MockStateInput`]s for one test, borrowing each mocked
/// effect's owned initializer bodies (E3). The twin of [`user_fn_refs`] for the
/// mock-state region material.
fn mock_state_inputs<'a>(states: &'a [super::mock::MockStateData<'a>]) -> Vec<MockStateInput<'a>> {
    states
        .iter()
        .map(|s| MockStateInput {
            key: s.key,
            param_local: s.param_local,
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

/// Discover and lower every top-level `test fn` in the app-owned modules of the
/// loaded closure. Each file is resolved once; each `test fn` body is lowered,
/// its user-fn callees discovered, and its interface dispatch resolved (skipping
/// the ambient `Assert::*` ops). The injected stdlib's own modules are skipped —
/// the tests are the app's.
fn lower_all_tests<'a>(
    loaded: &'a LoadedProject,
    app_root: &Path,
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
) -> Result<Vec<LoweredTest<'a>>, CompileError> {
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
        let signatures = lift_signatures(
            std::iter::once(ParsedModule {
                tree: &f.tree,
                src: &f.src,
                module: module_id,
            }),
            &analysis.linked.modules,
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
                loaded,
                analysis,
                &resolved,
                &signatures,
                interner,
            )? {
                out.push(test);
            }
        }
    }
    Ok(out)
}

/// Lower one `test fn` declaration to a [`LoweredTest`], or `Ok(None)` if it is
/// malformed / unresolved (already diagnosed by the front-end).
#[allow(clippy::too_many_arguments)] // irreducible: the decl, its file, module, the whole loaded closure (to find effect mocks, E2), the shared closure analysis, the file's resolved bodies + signatures, and the interner.
fn lower_one_test<'a>(
    td: TestDecl<'_>,
    f: &'a LoadedFile,
    module_id: ModuleId,
    loaded: &'a LoadedProject,
    analysis: &ClosureAnalysis,
    resolved: &ResolvedModule,
    signatures: &SignatureTable,
    interner: &mut Interner,
) -> Result<Option<LoweredTest<'a>>, CompileError> {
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
    let floor = ck_lower::lower_body(&hir, &TypeckResults::default());
    let cx = DiscoveryCx {
        tree: &f.tree,
        src: &f.src,
        scope,
        resolved,
        intrinsics: &analysis.intrinsics,
        signatures,
    };
    let mut user_fns = collect_user_fns(&floor, &cx, interner)?;
    // E2: resolve + lower the bundled `test { }` mocks for the effects this test
    // fn names as parameters, and route their ops to the mock fns. The mock fns
    // join the user-fn set (they are emitted like any callee); the OpId→mock-FnId
    // bindings pre-empt the provider tree-search in `build_op_dispatch`.
    let mocks = super::mock::lower_test_mocks(inner, &f.src, loaded, analysis, interner)?;
    user_fns.extend(mocks.fns);
    let dispatch = resolve_test_dispatch(
        &floor,
        &user_fns,
        analysis,
        &mocks.bindings,
        interner,
        &name,
    )?;
    Ok(Some(LoweredTest {
        name,
        floor,
        src: &f.src,
        user_fns,
        dispatch,
        mock_states: mocks.states,
    }))
}

/// Build the compile-time DI dispatch for one `test fn` — the mock-aware sibling
/// of [`super::resolve_dispatch`]. The test path routes effect-parameter ops
/// through their bundled `test { }` mock (E2), never the production
/// `config.{env}.ck` tie-break — so DI runs with an empty config, and the mock
/// pre-bindings supply those ops' op→fn decisions ahead of any provider search.
fn resolve_test_dispatch(
    entry: &floor_ir::Body,
    user_fns: &[LoweredUserFn<'_>],
    analysis: &ClosureAnalysis,
    mock_bindings: &std::collections::HashMap<ck_hir::OpId, ck_hir::FnId>,
    interner: &Interner,
    label: &str,
) -> Result<OpDispatch, CompileError> {
    let mut bodies: Vec<&floor_ir::Body> = Vec::with_capacity(user_fns.len() + 1);
    bodies.push(entry);
    bodies.extend(user_fns.iter().map(|u| &u.body));
    let (dispatch, diags) = crate::dispatch::build_op_dispatch(
        &bodies,
        &analysis.providers,
        &crate::config::EnvConfig::default(),
        interner,
        analysis.asserts,
        mock_bindings,
    );
    if !diags.is_empty() {
        return Err(CompileError::FrontEnd(super::render_all(&diags, label)));
    }
    Ok(dispatch)
}
