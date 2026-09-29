//! The test path's driver half — locate the live stdlib's CkLang **test
//! floor** (`Test.ck` + `Assert.ck` over `Meta.ck` / `Alloc.ck` / `Arena.ck`)
//! and emit the **freestanding test binary**: the test lifecycle runs in
//! CkLang, not in Rust. Model + surface: `docs/testing.md`; the observation
//! wire: `docs/meta-stream.md`.
//!
//! The seam condition is the closure itself (the FS5-Arena precedent, see
//! [`super::arena`]): a closure whose `Test` module declares a CkLang-bodied
//! `run_one` plus the four `= intrinsic` cell forms, whose `Assert` module
//! declares a CkLang-bodied `soft_check`, **and** whose `Arena` unit arms the
//! FS5 facts, compiles `ckc test` freestanding: each `test fn` body is hoisted
//! as an ordinary emitted user fn (under a driver-minted [`FnId`]) and a
//! synthetic `ck_entry` Floor body calls
//! `Test::run_one(actor_id, name, FuncAddr(body))` per test — sequential ids
//! from 1, the REAL name as a folded `Str` constant — summing the returned
//! failure flags as the suite exit code. A closure without the floor units is
//! an honest compile error; there is no Rust test runtime to fall back to.
//!
//! `Assert::check` / `Assert::equal` stay codegen's assert tier (predicate
//! evaluation + source-text/site materialization); this path arms
//! [`AssertOps::target`], retargeting the tier's observation call to the
//! emitted CkLang `Assert::soft_check`.
//!
//! **THE `FuncAddr` PRODUCER LIVES HERE, and it is the only one.** No CkLang
//! surface can spell a function value — LC8 closure conversion is where it
//! gets one — so the entry body this module synthesizes
//! ([`entry_body`] / [`run_one_call`]) is the single site in the compiler that
//! constructs an [`ExprKind::FuncAddr`] on a real program path. That address
//! crosses into `Test::run_one` as an `Address` and is called through
//! `Floor::call_indirect`, the floor's control machine-op. The seam is exactly
//! that one node: widening it (a function value in the surface, an argument or
//! a return across the indirect call) is LC8's, and would go through the
//! pass-declared `IndirectSig` the LC7 tier already emits — not through here.

use std::collections::HashSet;

use ck_codegen::{AssertOps, MemTypes, UserFn};
use ck_hir::{FnData, FnId, FnKind, Interner, ItemRef, Resolution};
use ck_load::LoadedProject;
use ck_lower::floor_ir::{
    Body, BodyBuilder, ConstVal, ExprId, ExprKind, Stmt, StmtKind, Terminator,
};
use ck_span::Span;

use crate::user_fns::user_callees;

use super::cross_module::lower_cross_module_fns;
use super::test_compile::{LoweredTest, lower_all_tests, merged_dispatch};
use super::{ClosureAnalysis, CompileError, SeamFacts, analyze_closure, typecheck, user_fn_refs};

/// The located CkLang test-floor unit — every one of them a real CkLang body:
/// the run's two boot halves, the entry-called `run_one`, and the
/// codegen-retargeted `soft_check`.
///
/// There is nothing else. The four pass-desugared cell forms
/// (`Test::arm`/`head`/`entries`/`disarm`) that used to sit here are DELETED
/// with the ambient cell they addressed (slice 3d, 2026-08-14): the verdicts
/// aggregate in the run's `AssertActor` instance, which the sink reaches by the
/// ordinary provider dispatch every declared instance is reached by.
#[derive(Clone, Copy, Debug)]
struct TestWiring {
    /// `TestBootstrap::begin()` — start the root Supervisor and boot the run's
    /// declared instances (the verdict aggregator among them).
    begin: FnId,
    /// `TestBootstrap::finish()` — read the aggregated tally, kill the
    /// aggregator (owner ruling #39), yield the suite exit code.
    finish: FnId,
    /// `Test::run_one(actor_id, name, behavior)` — the per-test supervised run.
    run_one: FnId,
    /// `Assert::soft_check(...)` — the codegen assert tier's retarget sink.
    soft_check: FnId,
}

/// Locate one module's CkLang-bodied fn `name` — the floor-unit seam, identical
/// in shape to [`super::arena::arena_wiring`].
fn module_fn(
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
    module: &str,
    name: &str,
) -> Option<FnId> {
    let module_sym = interner.intern(module);
    let module_id = analysis.linked.modules.module(module_sym)?;
    let scope = analysis.linked.modules.scope(module_id)?;
    let sym = interner.intern(name);
    let ItemRef::Fn(fn_id) = scope.lookup(sym).map(|e| e.item)? else {
        return None;
    };
    (!analysis.intrinsics.contains(fn_id)).then_some(fn_id)
}

/// Locate the closure's test-floor unit, if it declares the surface
/// [`TestWiring`] names — each of them a CkLang body.
fn test_wiring(analysis: &ClosureAnalysis, interner: &mut Interner) -> Option<TestWiring> {
    Some(TestWiring {
        begin: module_fn(analysis, interner, "TestBootstrap", "begin")?,
        finish: module_fn(analysis, interner, "TestBootstrap", "finish")?,
        run_one: module_fn(analysis, interner, "Test", "run_one")?,
        soft_check: module_fn(analysis, interner, "Assert", "soft_check")?,
    })
}

/// The honest error for a closure whose stdlib lacks a CkLang floor unit: the
/// stdlib IS the interface — there is no Rust runtime to fall back to.
fn missing_floor(unit: &str) -> CompileError {
    CompileError::FrontEnd(format!(
        "ckc: the stdlib closure does not ship {unit} — the freestanding test \
         floor is required (there is no Rust test runtime); pass `--stdlib` \
         pointing at the live stdlib"
    ))
}

/// Compile the app's `test fn`s **freestanding**, driven by the CkLang
/// `Test::run_one` — the one test path.
///
/// # Errors
/// [`CompileError`] for a front-end/type diagnostic, a lowering failure, a
/// codegen failure, a closure whose stdlib lacks the CkLang floor units
/// (`Test`/`Assert`/`Arena`), or an app that declares no `test fn`.
pub(super) fn compile_tests_freestanding(
    loaded: &LoadedProject,
    app_root: &std::path::Path,
    opt: ck_codegen::BackendOpt,
) -> Result<Vec<u8>, CompileError> {
    let mut interner = Interner::new();
    let mut analysis = analyze_closure(loaded, &mut interner, opt);
    analysis.settle_dispatch(&crate::config::EnvConfig::default(), &interner);
    let Some(wiring) = test_wiring(&analysis, &mut interner) else {
        return Err(missing_floor(
            "TestBootstrap.ck/Test.ck/Assert.ck (the CkLang test floor)",
        ));
    };
    // The `fn_main` law (FS5) applies to a test binary too — a test binary is
    // a program (#34/#41): a closure without `Arena.ck` stays INERT, because a
    // suite that never allocates needs no allocator. An allocation reached
    // with the table inert errors honestly in lowering — never a
    // missing-file gate on a program that reserves everything.
    let arena = super::arena::arena_wiring(&analysis, &mut interner);
    let seam = SeamFacts {
        arena: arena.map_or_else(ck_lower::ArenaFacts::new, |a| {
            ck_lower::ArenaFacts::armed(a.alloc)
        }),
        bounds: super::arena::bounds_wiring(&analysis, &mut interner),
        // The `ckc test` unit's roots are its `test fn`s, and the fold prices
        // the indirect dispatch `Test::run_one` reaches them through (2b) —
        // so this unit gets a real capacity, off the same one fold.
        trail_capacity: super::sizes::loaded_trail_capacity(loaded, app_root),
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
    // The ONE LC6 stamp registry for the whole test compile, threaded from
    // lowering (`lower_all_tests` mints each `test fn`'s generic-call stamps)
    // through to the cross-module emit below — the `fn main` discipline: one
    // `mono` from lowering through emission, never a fresh table that forgets
    // the entry-minted stamps.
    let mut mono = super::mono::MonoTable::new(tables.bound_templates.clone());
    // The test path dispatches under the empty config (`merged_dispatch`), so
    // its template providers are decided under it too.
    mono.dispatch_templates(crate::dispatch::template_providers(
        (&analysis.providers, &analysis.instances),
        &crate::config::EnvConfig::default(),
        &interner,
        &analysis.lowered,
        &|id| tables.bound_templates.contains_key(&id),
    ));
    let lowered = lower_all_tests(
        loaded,
        app_root,
        &analysis,
        &tables,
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
        &lowered,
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
    lowered: &[LoweredTest<'_>],
    analysis_tables: (&ClosureAnalysis, &super::Tables),
    wiring: (TestWiring, Option<super::arena::ArenaWiring>),
    seam: SeamFacts,
    // The interner and the SHARED LC6 stamp registry the `test fn` entry bodies
    // minted into — so an entry-minted cross-module stamp (`Alloc::write::<u8>`)
    // is lowered here through `stamp_origin`, not dropped as an unknown callee.
    emit: (&mut Interner, &mut super::mono::MonoTable),
) -> Result<Vec<u8>, CompileError> {
    let (interner, mono) = emit;
    let (analysis, tables) = analysis_tables;
    let (wiring, arena) = wiring;
    let union = super::test_compile::union_user_fns(lowered);
    let targets = floor_targets(lowered, &union, (wiring, arena), analysis);
    let mut mem_types = MemTypes::new();
    // The SHARED LC6 registry (threaded from `lower_all_tests`): a `test fn`'s
    // entry-minted cross-module stamp rides `lt.floor` as a `Ref`, is picked up
    // by `floor_targets`, and is lowered here via `stamp_origin` — the template
    // body with its type arguments substituted, under the SAME table that
    // minted it. A floor body's own concrete generic call still stamps here too.
    let mut floor_fns = lower_cross_module_fns(
        targets,
        loaded,
        analysis,
        tables,
        interner,
        seam,
        &mut mem_types,
        mono,
    )?;
    // THE DISPATCH ORDER IS `fn_main`'s (owner rulings #34/#41 — a test binary
    // is a program): scan the floor bodies BEFORE deciding, then lower whatever
    // the decision bound. `Assert.ck`'s sink calls the verdict aggregator's
    // operation, and that call is only a dispatch site if the scan can see it.
    let dispatch = {
        let floor_refs = user_fn_refs(&floor_fns);
        merged_dispatch(lowered, (&union, &floor_refs), analysis, loaded, interner)?
    };
    let already: HashSet<FnId> = floor_fns
        .iter()
        .map(|u| u.fn_id)
        .chain(union.iter().map(|u| u.fn_id))
        .collect();
    let mut provider_fns = super::fn_main::lower_dispatched_providers(
        &dispatch,
        &already,
        loaded,
        analysis,
        tables,
        interner,
        seam,
        &mut mem_types,
        mono,
    )?;
    floor_fns.append(&mut provider_fns);

    // Hoist each test body as a behavior fn under a driver-minted FnId (no
    // params, `Unit` return); the emitter pairs each with the entry's
    // `FuncAddr`s.
    let span = entry_span(lowered);
    let behaviors = mint_behaviors(lowered, span, interner);
    let mut shared_fns: Vec<UserFn> = union;
    shared_fns.extend(user_fn_refs(&floor_fns));

    let entry = entry_body(&behaviors, wiring, span);
    emit_object(
        lowered,
        (&entry, &behaviors, &shared_fns, &dispatch, &mem_types),
        (analysis, wiring, arena),
        interner,
    )
}

/// The cross-module floor targets seeding the FS3 fixpoint: `Test::run_one`
/// (the entry's callee), `Assert::soft_check` and `Arena::alloc` (both reached
/// only through codegen retargets — no `Ref` names them in any Floor body),
/// plus every cross-module direct callee of a test body / union fn. The
/// fixpoint pulls `Meta.ck` / `Alloc.ck` / `Test.ck`'s own callees transitively.
fn floor_targets(
    lowered: &[LoweredTest<'_>],
    union: &[UserFn<'_>],
    wiring: (TestWiring, Option<super::arena::ArenaWiring>),
    analysis: &ClosureAnalysis,
) -> std::collections::BTreeSet<FnId> {
    let (wiring, arena) = wiring;
    let already: HashSet<FnId> = union.iter().map(|u| u.fn_id).collect();
    let mut targets: std::collections::BTreeSet<FnId> = [
        wiring.begin,
        wiring.finish,
        wiring.run_one,
        wiring.soft_check,
    ]
    .into_iter()
    .collect();
    // BOTH halves of the FS5 pair: `alloc` is what a retargeted allocation
    // calls, `install` is what writes the header that call reads. Lowering only
    // `alloc` is what made every allocating `test fn` fail.
    targets.extend(arena.iter().flat_map(|a| [a.alloc, a.install]));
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
/// in declaration order — the ids the entry's `FuncAddr`s reference.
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
    parts: EmitParts<'_, '_>,
    wiring: (
        &ClosureAnalysis,
        TestWiring,
        Option<super::arena::ArenaWiring>,
    ),
    interner: &mut Interner,
) -> Result<Vec<u8>, CompileError> {
    let (entry, behaviors, shared_fns, dispatch, mem_types) = parts;
    let (analysis, wiring, arena) = wiring;
    // The assert tier's retarget: observations flow to the CkLang
    // `Assert::soft_check` instead of a Rust leaf.
    let asserts = AssertOps {
        target: Some(wiring.soft_check),
        ..analysis.asserts
    };
    let variants = super::build_variant_tags(interner);
    let test_fns: Vec<ck_codegen::TestFn> = lowered
        .iter()
        .map(|lt| ck_codegen::TestFn {
            name: &lt.name,
            body: &lt.floor,
            src: lt.src,
            // Effect mocks are not part of this slice — see the module docs.
            mocks: &[],
        })
        .collect();
    let shared = ck_codegen::SharedTestArtifacts {
        user_fns: shared_fns,
        mock_states: &[],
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
        alloc: arena.map(|a| a.alloc),
        install: arena.map(|a| a.install),
        mem_types,
    };
    // The `--opt` level rides the closure analysis (one chokepoint,
    // `analyze_closure`); a backend setting, not a lowering fact.
    // Stage 1 reconciles the RUN path's frames (`compile_project_program`); the
    // test binary's own emit measures the same numbers and its gate rides the
    // stage that gives `ckc test` a footprint door of its own.
    ck_codegen::emit_tests_object_freestanding(&test_fns, &shared, &fs_entry, analysis.opt)
        .map(|emitted| emitted.bytes)
        .map_err(CompileError::Codegen)
}

/// A source span for the synthetic entry's nodes: the first test body's own
/// span (the projection invariant — synthesized nodes inherit source spans).
fn entry_span(lowered: &[LoweredTest<'_>]) -> Span {
    let body = &lowered[0].floor;
    body.block(body.entry()).span
}

/// The synthetic `ck_entry` Floor body — the whole freestanding test entry:
///
/// ```text
/// TestBootstrap::begin();
/// Test::run_one(1, "<name>", FuncAddr(behavior_0));
/// Test::run_one(2, "<name>", FuncAddr(behavior_1));
/// return TestBootstrap::finish();
/// ```
///
/// Everything except the middle is CkLang, in `TestBootstrap.ck`: the boot, the
/// report and the kill. What is left here is the ONE node no CkLang surface can
/// spell — `FuncAddr`, a compiled test body's address — and the sequence of
/// calls that consume it. Constructed at the driver level exactly as the
/// `fn main` entry is.
///
/// The exit code comes from `finish()`, not from summing what `run_one`
/// returns, and that is deliberate: the suite tally is the AGGREGATOR'S state.
/// Reading it out of the actor is what makes a `tests: 2 passed, 1 failed`
/// report a statement about aggregation rather than about the entry's own
/// arithmetic.
fn entry_body(behaviors: &[(String, FnId)], wiring: TestWiring, span: Span) -> Body {
    let mut b = BodyBuilder::new(span);
    let entry = b.entry();
    let begin = niladic_call(&mut b, wiring.begin, span);
    b.push_stmt(
        entry,
        Stmt {
            kind: StmtKind::Expr(begin),
            span,
        },
    );
    for (i, (name, behavior)) in behaviors.iter().enumerate() {
        let call = run_one_call(&mut b, (i, name, *behavior), wiring.run_one, span);
        b.push_stmt(
            entry,
            Stmt {
                kind: StmtKind::Expr(call),
                span,
            },
        );
    }
    let finish = niladic_call(&mut b, wiring.finish, span);
    b.terminate(entry, Terminator::Return(Some(finish)));
    b.finish()
}

/// One `Mod::f()` call node — the two `TestBootstrap` halves of [`entry_body`].
fn niladic_call(b: &mut BodyBuilder, func: FnId, span: Span) -> ExprId {
    let callee = b.alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(func))), span);
    b.alloc(
        ExprKind::Call {
            callee,
            args: Vec::new(),
        },
        span,
    )
}

/// One `Test::run_one(index + 1, "<name>", FuncAddr(behavior))` call node —
/// the per-test half of [`entry_body`], split out for the R4 fn-LoC cap.
fn run_one_call(
    b: &mut BodyBuilder,
    test: (usize, &str, FnId),
    run_one: FnId,
    span: Span,
) -> ExprId {
    let (index, name, behavior) = test;
    let actor_id = b.alloc(
        ExprKind::Const(ConstVal::int_word(i64::try_from(index).unwrap_or(0) + 1)),
        span,
    );
    let test_name = b.alloc(
        ExprKind::Const(ConstVal::Str(name.to_owned().into_boxed_str())),
        span,
    );
    let fn_addr = b.alloc(ExprKind::FuncAddr { func: behavior }, span);
    let callee = b.alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(run_one))), span);
    b.alloc(
        ExprKind::Call {
            callee,
            args: vec![actor_id, test_name, fn_addr],
        },
        span,
    )
}
