//! FS-test's driver half — locate the live stdlib's CkLang **test floor**
//! (`Test.ck` + `Assert.ck` over `Meta.ck`/`Arena.ck`/`Supervisor.ck`) and
//! emit the **freestanding test binary**: the test lifecycle runs in CkLang,
//! not in `ck_rt_run_test` / `ck_rt_assert_check`.
//!
//! The seam condition is the closure itself (the FS5-Arena / `FS7a`
//! precedent): a closure whose `Test` module declares a CkLang-bodied
//! `run_one` plus the four `= intrinsic` cell forms, whose `Meta` module
//! declares the two `= intrinsic` string forms, whose `Assert` module
//! declares a CkLang-bodied `soft_check`, **and** whose `Arena`/`Supervisor`
//! units arm the FS5/FS7a facts, compiles `ckc test` freestanding: each
//! `test fn` body is hoisted as an ordinary emitted user fn (under a
//! driver-minted [`FnId`], the `ck_actor_behavior` shape) and a synthetic
//! `ck_entry` Floor body calls `Test::run_one(actor_id, name, FuncAddr(body))`
//! per test — sequential ids from 1 (the libc recorder's), the REAL name as a
//! folded `Str` constant — summing the returned failure flags as the suite
//! exit code. The `TestStarted` / `AssertEvaluated` / `TestPassed`|`TestFailed`
//! triad, the per-test fresh arena, and the failed-assert accumulation all
//! happen inside the lowered CkLang floor. Since FS8 this is the ONLY test
//! path — a closure without the floor units is an honest compile error.
//!
//! `Assert::check` / `Assert::equal` stay codegen's assert tier (predicate
//! evaluation + source-text/site materialization); this path arms
//! [`AssertOps::target`], retargeting the tier's observation call from the
//! `ck_rt_assert_check` leaf to the emitted CkLang `Assert::soft_check`.
//!
//! LC6 stamps NOW thread through the test entry bodies, exactly as on the
//! `fn main` path (`compile::test_compile::lower_one_test`): a generic call in
//! a `test fn` body (`Alloc::write::<u8>`) mints its stamp through the ONE
//! `mono` registry threaded from lowering into this cross-module emit, so an
//! entry-minted cross-module stamp is lowered here via `stamp_origin` — no
//! divergent test path. `Memory::*` turbofish widths are collected for every
//! stamped/floor body (the cross-module fixpoint, per-stamp keyed); a `Memory`
//! machine-op *directly in a test body* is still outside this path's frame and
//! fails codegen honestly. Mocks are freestanding (FS-test): the codegen tier
//! retargets their allocations to `Arena::alloc` and lays CFG byte loops.

use std::collections::{HashMap, HashSet};

use ck_codegen::{AssertOps, MemTypes, UserFn};
use ck_hir::{FnData, FnId, FnKind, Interner, ItemRef, LocalId, Resolution};
use ck_load::LoadedProject;
use ck_lower::floor_ir::{
    Body, BodyBuilder, ConstVal, ExprId, ExprKind, LetBinding, ScalarBinOp, Stmt, StmtKind,
    Terminator,
};
use ck_span::Span;

use crate::user_fns::user_callees;

use super::cross_module::lower_cross_module_fns;
use super::test_compile::{LoweredTest, MockCache, lower_all_tests, merged_dispatch};
use super::{ClosureAnalysis, CompileError, SeamFacts, analyze_closure, typecheck, user_fn_refs};

/// The located CkLang test-floor unit: the entry-called `run_one` and the
/// codegen-retargeted `soft_check` (real bodies), plus the six pass-desugared
/// special forms ([`ck_lower::TestForm`]).
#[derive(Clone, Copy, Debug)]
struct TestWiring {
    /// `Test::run_one(actor_id, name, behavior)` — the per-test supervised run.
    run_one: FnId,
    /// `Test::arm(head, entries)` — `= intrinsic`, pass-desugared.
    arm: FnId,
    /// `Test::head()` — `= intrinsic`, pass-desugared.
    head: FnId,
    /// `Test::entries()` — `= intrinsic`, pass-desugared.
    entries: FnId,
    /// `Test::disarm()` — `= intrinsic`, pass-desugared.
    disarm: FnId,
    /// `Assert::soft_check(...)` — the codegen assert tier's retarget sink.
    soft_check: FnId,
}

/// Locate one module's fn `name`, filtered on whether it must be
/// intrinsic-marked (a special form) or CkLang-bodied (a real floor fn).
fn module_fn(
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
    module: &str,
    name: &str,
    intrinsic: bool,
) -> Option<FnId> {
    let module_sym = interner.intern(module);
    let module_id = analysis.linked.modules.module(module_sym)?;
    let scope = analysis.linked.modules.scope(module_id)?;
    let sym = interner.intern(name);
    let ItemRef::Fn(fn_id) = scope.lookup(sym).map(|e| e.item)? else {
        return None;
    };
    (analysis.intrinsics.contains(fn_id) == intrinsic).then_some(fn_id)
}

/// Locate the closure's test-floor unit, if it declares the FS-test surface
/// (see [`TestWiring`] — each form must carry the right body kind, the
/// `supervisor_wiring` discipline).
fn test_wiring(analysis: &ClosureAnalysis, interner: &mut Interner) -> Option<TestWiring> {
    Some(TestWiring {
        run_one: module_fn(analysis, interner, "Test", "run_one", false)?,
        arm: module_fn(analysis, interner, "Test", "arm", true)?,
        head: module_fn(analysis, interner, "Test", "head", true)?,
        entries: module_fn(analysis, interner, "Test", "entries", true)?,
        disarm: module_fn(analysis, interner, "Test", "disarm", true)?,
        soft_check: module_fn(analysis, interner, "Assert", "soft_check", false)?,
    })
}

/// The honest FS8 error for a closure whose stdlib lacks a CkLang floor unit:
/// the stdlib IS the interface — there is no Rust runtime to fall back to.
fn missing_floor(unit: &str) -> CompileError {
    CompileError::FrontEnd(format!(
        "ckc: the stdlib closure does not ship {unit} — the freestanding floor \
         is required (the libc/`ck_rt` fallback was deleted at FS8); pass \
         `--stdlib` pointing at the live stdlib"
    ))
}

/// Compile the app's `test fn`s **freestanding**, driven by the CkLang
/// `Test::run_one` — the one test path since FS8.
///
/// # Errors
/// [`CompileError`] for a front-end/type diagnostic, a lowering failure, a
/// codegen failure, a closure whose stdlib lacks the CkLang floor units
/// (`Test`/`Assert`/`Supervisor`/`Arena` — there is no libc fallback), or an
/// app that declares no `test fn`.
pub(super) fn compile_tests_freestanding(
    loaded: &LoadedProject,
    app_root: &std::path::Path,
    opt: ck_codegen::BackendOpt,
) -> Result<Vec<u8>, CompileError> {
    let mut interner = Interner::new();
    let analysis = analyze_closure(loaded, &mut interner, opt);
    let Some(wiring) = test_wiring(&analysis, &mut interner) else {
        return Err(missing_floor("Test.ck/Assert.ck (the CkLang test floor)"));
    };
    let Some(sup) = super::supervisor::supervisor_wiring(&analysis, &mut interner) else {
        return Err(missing_floor("Supervisor.ck"));
    };
    let Some(arena) = super::arena::arena_wiring(&analysis, &mut interner) else {
        return Err(missing_floor("Arena.ck"));
    };
    let seam = SeamFacts {
        arena: ck_lower::ArenaFacts::armed(arena.alloc),
        supervisor: ck_lower::SupervisorFacts::armed(
            sup.dispatch,
            sup.adopt,
            sup.evict,
            sup.raise_word,
        ),
        test: ck_lower::TestFacts::armed((wiring.arm, wiring.head, wiring.entries, wiring.disarm)),
        loops: super::arena::bounds_wiring(&analysis, &mut interner)
            .map_or_else(ck_lower::LoopFacts::new, ck_lower::LoopFacts::armed),
        scheduler: super::kernel::scheduler_facts(&analysis, &mut interner),
    };
    let tables = typecheck::typecheck_app_closure(
        loaded,
        app_root,
        None,
        &analysis.linked,
        &analysis.effects,
        typecheck::Surface::Tests,
        &mut interner,
    )?;
    let mut mocks: MockCache = HashMap::new();
    // The ONE LC6 stamp registry for the whole test compile, threaded from
    // lowering (`lower_all_tests` mints each `test fn`'s generic-call stamps)
    // through to the cross-module emit below (`emit_freestanding_tests` lowers a
    // cross-module stamp via `stamp_origin`) — the `fn main` discipline: one
    // `mono` from lowering through emission, never a fresh table that forgets
    // the entry-minted stamps.
    let mut mono = super::mono::MonoTable::new();
    let lowered = lower_all_tests(
        loaded,
        app_root,
        &analysis,
        &tables,
        &mut mocks,
        &mut interner,
        (seam, &mut mono),
    )?;
    if lowered.is_empty() {
        return Err(CompileError::NoMain(format!(
            "ckc: no `test fn` declared in the app at `{}` to run",
            app_root.display()
        )));
    }
    emit_freestanding_tests(
        loaded,
        (&lowered, &mocks),
        (&analysis, &tables),
        (wiring, arena),
        seam,
        (&mut interner, &mut mono),
    )
}

/// Lower the floor fns, synthesize the entry, and emit the freestanding test
/// object through [`ck_codegen::emit_tests_object_freestanding`]. A reachable
/// leaf with no freestanding lowering fails inside codegen, honestly.
fn emit_freestanding_tests(
    loaded: &LoadedProject,
    tests: (&[LoweredTest<'_>], &MockCache<'_>),
    analysis_tables: (&ClosureAnalysis, &super::Tables),
    wiring: (TestWiring, super::arena::ArenaWiring),
    seam: SeamFacts,
    // The interner and the SHARED LC6 stamp registry the `test fn` entry bodies
    // minted into — so an entry-minted cross-module stamp (`Alloc::write::<u8>`)
    // is lowered here through `stamp_origin`, not dropped as an unknown callee.
    emit: (&mut Interner, &mut super::mono::MonoTable),
) -> Result<Vec<u8>, CompileError> {
    let (interner, mono) = emit;
    let (lowered, mocks) = tests;
    let (analysis, tables) = analysis_tables;
    let (wiring, arena) = wiring;
    // The deduped union of every test's ordinary user-fn callees plus every
    // shared mock op / `seed fn` (P2.6's union, unchanged).
    let union = super::test_compile::union_user_fns(lowered, mocks);
    let dispatch = merged_dispatch(lowered, &union, mocks, analysis, loaded, interner)?;

    let targets = floor_targets(lowered, &union, (wiring, arena), analysis);
    let mut mem_types = MemTypes::new();
    // The SHARED LC6 registry (threaded from `lower_all_tests`): a `test fn`'s
    // entry-minted cross-module stamp rides `lt.floor` as a `Ref`, is picked up
    // by `floor_targets`, and is lowered here via `stamp_origin` — the template
    // body with its type arguments substituted, under the SAME table that minted
    // it. A floor body's own concrete generic call still stamps here too.
    let floor_fns = lower_cross_module_fns(
        targets,
        loaded,
        analysis,
        tables,
        interner,
        seam,
        &mut mem_types,
        mono,
    )?;

    // Hoist each test body as a behavior fn under a driver-minted FnId (the
    // `ck_actor_behavior` shape: no params, `Unit` return); the emitter pairs
    // each with its mock regions.
    let span = entry_span(lowered);
    let behaviors = mint_behaviors(lowered, span, interner);
    let mut shared_fns: Vec<UserFn> = union;
    shared_fns.extend(user_fn_refs(&floor_fns));

    let entry = entry_body(&behaviors, wiring.run_one, span);
    emit_object(
        lowered,
        mocks,
        (&entry, &behaviors, &shared_fns, &dispatch, &mem_types),
        (analysis, wiring, arena),
        interner,
    )
}

/// The cross-module floor targets seeding the FS3 fixpoint: `Test::run_one`
/// (the entry's callee), `Assert::soft_check` and `Arena::alloc` (both reached
/// only through codegen retargets — no `Ref` names them in any Floor body),
/// plus every cross-module direct callee of a test body / union fn. The
/// fixpoint pulls `Meta.ck` / `Arena.ck` / `Test.ck`'s own callees transitively.
fn floor_targets(
    lowered: &[LoweredTest<'_>],
    union: &[UserFn<'_>],
    wiring: (TestWiring, super::arena::ArenaWiring),
    analysis: &ClosureAnalysis,
) -> HashSet<FnId> {
    let (wiring, arena) = wiring;
    let already: HashSet<FnId> = union.iter().map(|u| u.fn_id).collect();
    let mut targets: HashSet<FnId> = [wiring.run_one, wiring.soft_check, arena.alloc]
        .into_iter()
        .collect();
    for body in lowered
        .iter()
        .map(|lt| &lt.floor)
        .chain(union.iter().map(|u| u.body))
    {
        targets.extend(
            user_callees(body, &analysis.intrinsics)
                .into_iter()
                .filter(|c| !already.contains(c)),
        );
    }
    targets
}

/// Mint one behavior [`FnId`] per test (paired with the test's display name),
/// in test order — the ids the entry's `FuncAddr`s reference.
fn mint_behaviors(
    lowered: &[LoweredTest<'_>],
    span: Span,
    interner: &mut Interner,
) -> Vec<(String, FnId)> {
    lowered
        .iter()
        .enumerate()
        .map(|(i, lt)| {
            let name = interner.intern(&format!("ck_test_behavior_{i}"));
            let fn_id = interner.alloc_fn(FnData {
                name,
                span,
                kind: FnKind::Regular,
            });
            (lt.name.clone(), fn_id)
        })
        .collect()
}

/// The assembled emit inputs [`emit_object`] consumes beside the per-test
/// material: the synthetic entry body, the minted `(name, FnId)` behaviors,
/// the shared (union + floor) fns, the merged dispatch, and the FS4 width map.
type EmitParts<'a, 'b> = (
    &'a Body,
    &'a [(String, FnId)],
    &'a [UserFn<'b>],
    &'a ck_codegen::OpDispatch,
    &'a MemTypes,
);

/// Assemble the shared artifacts (with the assert retarget armed) and emit the
/// freestanding test object. `parts` is
/// `(entry, behaviors, shared fns, dispatch, mem types)`.
fn emit_object(
    lowered: &[LoweredTest<'_>],
    mocks: &MockCache<'_>,
    parts: EmitParts<'_, '_>,
    wiring: (&ClosureAnalysis, TestWiring, super::arena::ArenaWiring),
    interner: &mut Interner,
) -> Result<Vec<u8>, CompileError> {
    let (entry, behaviors, shared_fns, dispatch, mem_types) = parts;
    let (analysis, wiring, arena) = wiring;
    // The assert tier's retarget (FS-test): observations flow to the CkLang
    // `Assert::soft_check` instead of the `ck_rt_assert_check` leaf.
    let asserts = AssertOps {
        target: Some(wiring.soft_check),
        ..analysis.asserts
    };
    let variants = super::build_variant_tags(interner);
    let mock_states = super::test_compile::shared_mock_states(mocks);
    let test_mock_lists: Vec<Vec<ck_codegen::TestMock>> = lowered
        .iter()
        .map(|lt| super::test_compile::test_mocks(lt, mocks))
        .collect();
    let test_fns: Vec<ck_codegen::TestFn> = lowered
        .iter()
        .zip(&test_mock_lists)
        .map(|(lt, tm)| ck_codegen::TestFn {
            name: &lt.name,
            body: &lt.floor,
            src: lt.src,
            mocks: tm,
        })
        .collect();
    let shared = ck_codegen::SharedTestArtifacts {
        user_fns: shared_fns,
        mock_states: &mock_states,
        intrinsics: &analysis.intrinsics,
        dispatch,
        asserts,
        variants: &variants,
        reshape: &analysis.reshape,
    };
    let behavior_ids: Vec<FnId> = behaviors.iter().map(|(_, id)| *id).collect();
    let fs_entry = ck_codegen::FreestandingTestEntry {
        entry,
        src: lowered[0].src,
        behaviors: &behavior_ids,
        alloc: arena.alloc,
        mem_types,
    };
    // The `--opt` level rides the closure analysis (one chokepoint,
    // `analyze_closure`); a backend setting, not a lowering fact.
    ck_codegen::emit_tests_object_freestanding(&test_fns, &shared, &fs_entry, analysis.opt)
        .map_err(|e| CompileError::Codegen(format!("ckc: codegen failed: {e}")))
}

/// A source span for the synthetic entry's nodes: the first test body's own
/// span (the projection invariant — synthesized nodes inherit source spans).
fn entry_span(lowered: &[LoweredTest<'_>]) -> Span {
    let body = &lowered[0].floor;
    body.block(body.entry()).span
}

/// The synthetic `ck_entry` Floor body — the whole freestanding test entry:
/// `let f_i = Test::run_one(i + 1, "<name>", FuncAddr(behavior_i));` per test
/// (sequential actor ids from 1, the libc recorder's), then
/// `return f_0 + f_1 + …` — the failed-test count, the suite exit code.
/// Constructed at the driver level exactly as the `FS7a` actor entry is.
fn entry_body(behaviors: &[(String, FnId)], run_one: FnId, span: Span) -> Body {
    let mut b = BodyBuilder::new(span);
    let entry = b.entry();
    let mut sum: Option<ExprId> = None;
    for (i, (name, behavior)) in behaviors.iter().enumerate() {
        let actor_id = b.alloc(
            ExprKind::Const(ConstVal::int_word(i64::try_from(i).unwrap_or(0) + 1)),
            span,
        );
        let test_name = b.alloc(
            ExprKind::Const(ConstVal::Str(name.clone().into_boxed_str())),
            span,
        );
        let fn_addr = b.alloc(ExprKind::FuncAddr { func: *behavior }, span);
        let callee = b.alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(run_one))), span);
        let call = b.alloc(
            ExprKind::Call {
                callee,
                args: vec![actor_id, test_name, fn_addr],
            },
            span,
        );
        let local = LocalId(u32::try_from(i).unwrap_or(u32::MAX));
        b.push_stmt(
            entry,
            Stmt {
                kind: StmtKind::Let {
                    binding: LetBinding::Simple(Some(local)),
                    value: call,
                },
                span,
            },
        );
        let read = b.alloc(ExprKind::Ref(Resolution::Local(local)), span);
        sum = Some(match sum {
            None => read,
            Some(acc) => b.alloc(
                ExprKind::ScalarOp {
                    op: ScalarBinOp::Add,
                    ty: ck_hir::LeafRepr::word_int(),
                    a: acc,
                    b: read,
                },
                span,
            ),
        });
    }
    b.terminate(entry, Terminator::Return(sum));
    b.finish()
}
