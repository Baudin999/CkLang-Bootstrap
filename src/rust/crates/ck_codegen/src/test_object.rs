//! `test fn` binary emission (slice P2.1) — the codegen half of test execution.
//!
//! Where [`super::emit_actor_object`] emits an actor binary and
//! [`super::emit_fn_main_object`] a `fn main` binary, [`emit_tests_object`] emits
//! a binary that runs a project's `test fn`s. Each `test fn` lowers to its own
//! local behavior function (the same effect walk an actor `spawn` body uses,
//! reused via [`super::ActorBehavior`]); the binary's `main` calls the floor's
//! `ck_rt_run_test` once per test, which wraps it in the `TestStarted` /
//! `AssertEvaluated` / `TestPassed`|`TestFailed` observation triad, and returns
//! the failed-test count as the process exit code.

use std::collections::HashMap;

use cranelift_codegen::Context;
use cranelift_codegen::ir::{AbiParam, InstBuilder, Type, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use ck_hir::{FnId, LocalId};

use ck_lower::floor_ir;

use super::actor::emit_behavior_fn;
use super::mock_state::{
    MockRegionEmit, MockStateCx, MockStateInput, StateRegion, build_region, op_body_cx,
};
use super::{
    ActorBehavior, AssertOps, CodegenError, IntrinsicTargets, OpDispatch, UserFn, VariantTags,
    host_isa, user_fn,
};

/// The floor symbol a test binary's `main` calls per `test fn` to run it as a
/// test actor and emit its lifecycle + assert observations (P2.1). Defined by
/// `ck_rt`'s static library (`ck_rt::assert::ck_rt_run_test`); imported here and
/// resolved against `libck_rt.a` at link time.
const RUN_TEST_SYMBOL: &str = "ck_rt_run_test";

/// One discovered top-level `test fn` ready for codegen: its display name, the
/// lowered Floor IR of its body, that body's source, and the stateful mocked
/// effects it names as parameters. The resolution maps (intrinsics / dispatch /
/// asserts / variants), the user functions, and the mock-state region material
/// are **shared** across every test in the one object ([`SharedTestArtifacts`],
/// P2.6) — a user fn or mock op fn called by several tests is emitted once, not
/// per test — so this per-test struct carries only what actually differs.
pub struct TestFn<'a> {
    /// The test's display name (its `fn` name).
    pub name: &'a str,
    /// The lowered Floor IR of the test's block body.
    pub body: &'a floor_ir::Body,
    /// The body's source text, for recovering literal values from spans.
    pub src: &'a str,
    /// The stateful mocked effects this test names as parameters (E3): each pairs
    /// a shared region `key` with the test's own parameter [`LocalId`] projecting
    /// it (`s.field`). The region's global handle + layout + op code are shared
    /// per effect; this test re-inits the region at its entry and reads it through
    /// `param_local`.
    pub mocks: &'a [TestMock],
}

/// One stateful mocked effect a `test fn` names: the shared region `key` (the
/// effect id) and the test's own parameter [`LocalId`] projecting the region in
/// the test body. Region code + layout are shared per effect (P2.6); only this
/// projecting param is per-test.
pub struct TestMock {
    /// The shared region key (the effect id) — matches a [`MockStateInput::key`].
    pub key: u32,
    /// The `test fn` parameter [`LocalId`] naming this effect (whole-region access
    /// in the test body).
    pub param_local: LocalId,
}

/// The material shared by **every** `test fn` in the one test object (P2.6): the
/// deduped union of user + mock op fns (emitted once), the per-effect mock-state
/// region inputs (declared once, re-init per test), and the resolution maps every
/// body lowers through. Emitting shared code once is what keeps two tests that
/// call the same user fn (`greet`) — or dispatch to the same mock op (`Log::info`)
/// — from emitting a duplicate `ck_user_fn_<id>` / `ck_mock_state_<id>` symbol.
pub struct SharedTestArtifacts<'a> {
    /// The deduped union of every user function reachable from any test body plus
    /// every bundled mock op / `seed fn` (each with a stable [`FnId`]). Declared +
    /// defined once; every test's behavior resolves calls through the one map.
    pub user_fns: &'a [UserFn<'a>],
    /// One [`MockStateInput`] per stateful mocked effect (keyed by effect id): its
    /// region layout, global handle, field initializers, and op/seed fn ids.
    pub mock_states: &'a [MockStateInput<'a>],
    /// Which callee `FnId`s are floor intrinsics and their `(module, op)` names.
    pub intrinsics: &'a IntrinsicTargets,
    /// Compile-time DI for the interface ops the bodies call — one merged dispatch
    /// over all test + user-fn bodies (bindings are consistent across tests).
    pub dispatch: &'a OpDispatch,
    /// The ambient `Assert::*` op ids the bodies call (P2.1).
    pub asserts: AssertOps,
    /// The bare-variant discriminant map (P2.3): each `data` variant's own
    /// `TypeId` to its integer tag.
    pub variants: &'a VariantTags,
}

/// One test lowered to codegen artifacts: the embedded name data symbol, its
/// byte length, and the behavior function the floor runs for it.
struct EmittedTest {
    name_id: DataId,
    name_len: usize,
    behavior: FuncId,
}

/// Emit a host object whose `main` runs every discovered `test fn` (P2.1). Each
/// test lowers to a local behavior function; `main` calls the floor's
/// `ck_rt_run_test(name_ptr, name_len, behavior)` per test (which emits
/// `TestStarted` / `AssertEvaluated` / `TestPassed`|`TestFailed`) and returns the
/// count of failed tests as the process exit code — a non-zero exit for a failed
/// suite, `0` when every test passed.
///
/// # Errors
/// [`CodegenError`] if any test body is outside this slice's frame (soft
/// `Assert::*` over `Int` / `String` literals) or Cranelift fails.
pub fn emit_tests_object(
    tests: &[TestFn<'_>],
    shared: &SharedTestArtifacts<'_>,
) -> Result<Vec<u8>, CodegenError> {
    let isa = host_isa()?;
    let pointer = isa.pointer_type();
    let object_builder = ObjectBuilder::new(isa, "ck_program", default_libcall_names())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut module = ObjectModule::new(object_builder);

    let run_id = declare_run_test(&mut module, pointer)?;

    // P2.6 — emit the shared code ONCE for the whole object: lay out each
    // stateful mocked effect's region, bind the mock op fns to their region
    // field access, then declare + define the deduped union of user + mock op
    // fns; every test's behavior reuses the one FnId→FuncId map (no dup symbol).
    let regions = build_regions(&mut module, pointer, shared.mock_states)?;
    let op_cx = build_op_cx(shared.mock_states, &regions);
    let user_ids = user_fn::emit_user_fns(
        &mut module,
        pointer,
        shared.user_fns,
        (
            shared.intrinsics,
            shared.dispatch,
            shared.asserts,
            shared.variants,
            &super::EMPTY_MEM_TYPES,
        ),
        &op_cx,
        None, // the libc test path keeps the `ck_rt` leaves until FS8
    )?;

    let mut emitted = Vec::with_capacity(tests.len());
    for (index, test) in tests.iter().enumerate() {
        emitted.push(emit_one_test(
            &mut module,
            pointer,
            index,
            test,
            shared,
            &user_ids,
            &regions,
        )?);
    }

    let mut main_sig = module.make_signature();
    main_sig.returns.push(AbiParam::new(types::I32));
    let main_id = module
        .declare_function("main", Linkage::Export, &main_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut ctx = module.make_context();
    ctx.func.signature = main_sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    build_tests_main(
        &mut module,
        &mut ctx,
        &mut fb_ctx,
        run_id,
        &emitted,
        pointer,
    );
    module
        .define_function(main_id, &mut ctx)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    module.clear_context(&mut ctx);

    module
        .finish()
        .emit()
        .map_err(|e| CodegenError::Backend(e.to_string()))
}

/// Declare the imported `i32 ck_rt_run_test(const u8 *name, usize len,
/// void (*behavior)())` floor symbol a test binary's `main` calls per test.
/// Split out of [`emit_tests_object`] so that function stays under the R4
/// per-function line cap.
fn declare_run_test(module: &mut ObjectModule, pointer: Type) -> Result<FuncId, CodegenError> {
    let mut run_sig = module.make_signature();
    run_sig.params.push(AbiParam::new(pointer));
    run_sig.params.push(AbiParam::new(pointer));
    run_sig.params.push(AbiParam::new(pointer));
    run_sig.returns.push(AbiParam::new(types::I32));
    module
        .declare_function(RUN_TEST_SYMBOL, Linkage::Import, &run_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))
}

/// Lower one `test fn`'s behavior function (a unique local symbol) and its
/// embedded name data symbol. The user + mock op fns and the mock-state regions
/// are already emitted once for the whole object (P2.6); this reuses the shared
/// `user_ids` map and `regions`, pairing each with the test's own param locals.
fn emit_one_test(
    module: &mut ObjectModule,
    pointer: Type,
    index: usize,
    test: &TestFn<'_>,
    shared: &SharedTestArtifacts<'_>,
    user_ids: &HashMap<FnId, FuncId>,
    regions: &HashMap<u32, StateRegion>,
) -> Result<EmittedTest, CodegenError> {
    let behavior = ActorBehavior {
        body: test.body,
        src: test.src,
        intrinsics: shared.intrinsics,
        dispatch: shared.dispatch,
        user_fns: shared.user_fns,
        asserts: shared.asserts,
        variants: shared.variants,
    };
    let mocks = test_mock_emits(test.mocks, shared.mock_states, regions);
    let symbol = format!("ck_test_behavior_{index}");
    // LC10: the test path keeps `CrashSink::None` — tests assert and never
    // raise (`mock_testing_model`); a raising test body stays an honest
    // pre-LC10 failure until the FS-test floor lands.
    let behavior_id = emit_behavior_fn(
        module,
        pointer,
        &behavior,
        user_ids,
        &symbol,
        &mocks,
        super::raise::CrashSink::None,
        None,
    )?;

    let name_id = module
        .declare_data(
            &format!("ck_test_name_{index}"),
            Linkage::Local,
            false,
            false,
        )
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut name_data = DataDescription::new();
    name_data.define(test.name.as_bytes().to_vec().into_boxed_slice());
    module
        .define_data(name_id, &name_data)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    Ok(EmittedTest {
        name_id,
        name_len: test.name.len(),
        behavior: behavior_id,
    })
}

/// Lay out every stateful mocked effect's region **once** for the whole object
/// (P2.6), keyed by effect id: each declares its one per-effect global
/// base-pointer handle (`ck_mock_state_<key>`) and the record-style field layout.
/// Every test that mocks the effect shares this region, re-initializing it at its
/// own (sequential) entry.
fn build_regions(
    module: &mut ObjectModule,
    pointer: Type,
    mock_states: &[MockStateInput<'_>],
) -> Result<HashMap<u32, StateRegion>, CodegenError> {
    let mut regions = HashMap::with_capacity(mock_states.len());
    for input in mock_states {
        regions.insert(input.key, build_region(module, pointer, input)?);
    }
    Ok(regions)
}

/// The op-body field access cx per mock op / seed fn (E3 read + E4 mutate): each
/// of an effect's op fns *and* `seed fn`s reads/mutates that effect's state
/// fields as bare siblings, so each maps to that region's [`op_body_cx`]. Fully
/// owned (clones the `Rc` slot layout). Built once for the shared op-fn emission.
fn build_op_cx(
    mock_states: &[MockStateInput<'_>],
    regions: &HashMap<u32, StateRegion>,
) -> HashMap<FnId, MockStateCx> {
    let mut op_cx = HashMap::new();
    for input in mock_states {
        let Some(region) = regions.get(&input.key) else {
            continue;
        };
        for &fn_id in input.op_fns.iter().chain(&input.seed_fns) {
            op_cx.insert(fn_id, op_body_cx(region));
        }
    }
    op_cx
}

/// Pair each of one test's named stateful mocks with the shared region it
/// projects — cloning the per-effect region handle (cheap) and borrowing that
/// effect's field initializers + seed fns from the shared inputs — into the
/// [`MockRegionEmit`]s the behavior fn consumes (region re-init at test entry +
/// `s.field` projection through `param_local`).
fn test_mock_emits<'a>(
    test_mocks: &[TestMock],
    mock_states: &'a [MockStateInput<'a>],
    regions: &HashMap<u32, StateRegion>,
) -> Vec<MockRegionEmit<'a>> {
    test_mocks
        .iter()
        .filter_map(|tm| {
            let input = mock_states.iter().find(|i| i.key == tm.key)?;
            let region = regions.get(&tm.key)?.clone();
            Some(MockRegionEmit {
                region,
                param_local: tm.param_local,
                fields: &input.fields,
                seed_fns: &input.seed_fns,
            })
        })
        .collect()
}

/// The driver-synthesized **freestanding** test entry (FS-test): the synthetic
/// `ck_entry` Floor body (`Test::run_one` per test, summed failure count), its
/// source (for span-recovered literals), the driver-minted per-test behavior
/// [`FnId`]s the entry's `FuncAddr`s reference (test order), the CkLang
/// `Arena::alloc` the codegen-tier allocations retarget to, and the merged
/// FS4 `Memory` turbofish width map the floor units lower with.
pub struct FreestandingTestEntry<'a> {
    /// The synthetic entry Floor body.
    pub entry: &'a floor_ir::Body,
    /// The entry body's source text.
    pub src: &'a str,
    /// The per-test behavior `FnId`s, in `tests` order.
    pub behaviors: &'a [FnId],
    /// The CkLang `Arena::alloc` (among [`SharedTestArtifacts::user_fns`]).
    pub alloc: FnId,
    /// The FS4 turbofish width map for the floor units' `Memory` leaves.
    pub mem_types: &'a super::MemTypes,
}

/// Emit the **freestanding** test object (FS-test) — the no-libc/no-`ck_rt`
/// twin of [`emit_tests_object`]: the shared mock regions + user fns emit
/// exactly as the libc path's (with the codegen-tier alloc retarget armed —
/// mock allocations call the CkLang `Arena::alloc` over the current-arena
/// cell, byte copies/compares lay CFG loops), each `test fn` lowers to a
/// behavior fn (mock region init + seeds + body), and the exported `ck_entry`
/// walks the driver-synthesized entry body — `Test::run_one` per test —
/// returning the summed failure count the hand-asm `_start` forwards as the
/// suite exit status.
///
/// # Errors
/// [`CodegenError`] if a body is outside the emitted frame or Cranelift fails.
pub fn emit_tests_object_freestanding(
    tests: &[TestFn<'_>],
    shared: &SharedTestArtifacts<'_>,
    entry: &FreestandingTestEntry<'_>,
) -> Result<Vec<u8>, CodegenError> {
    // Non-PIC: linked `-no-pie -static` (the FS1 decision).
    let isa = super::host_isa_with(false)?;
    let pointer = isa.pointer_type();
    let object_builder = ObjectBuilder::new(isa, "ck_program", default_libcall_names())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut module = ObjectModule::new(object_builder);

    let regions = build_regions(&mut module, pointer, shared.mock_states)?;
    let op_cx = build_op_cx(shared.mock_states, &regions);
    let user_ids = user_fn::emit_user_fns(
        &mut module,
        pointer,
        shared.user_fns,
        (
            shared.intrinsics,
            shared.dispatch,
            shared.asserts,
            shared.variants,
            entry.mem_types,
        ),
        &op_cx,
        Some(entry.alloc),
    )?;
    let alloc_target = *user_ids.get(&entry.alloc).ok_or_else(|| {
        CodegenError::Backend("arena alloc fn was not among the emitted user fns".to_owned())
    })?;

    // Each test's behavior fn — mock region init + seeds + the body — under
    // its driver-minted FnId, so the entry's `FuncAddr`s resolve.
    let mut entry_ids = user_ids.clone();
    for (index, (test, behavior_fn)) in tests.iter().zip(entry.behaviors).enumerate() {
        let func = emit_one_test_freestanding(
            &mut module,
            pointer,
            (index, test),
            shared,
            (&user_ids, alloc_target),
            &regions,
        )?;
        entry_ids.insert(*behavior_fn, func);
    }

    define_freestanding_entry(
        &mut module,
        pointer,
        shared,
        entry,
        (&entry_ids, alloc_target),
    )?;
    module
        .finish()
        .emit()
        .map_err(|e| CodegenError::Backend(e.to_string()))
}

/// Lower one `test fn`'s behavior fn on the freestanding path — the
/// [`emit_one_test`] twin with the codegen-tier alloc retarget armed. Tests
/// assert and never raise (`mock_testing_model`); a raise that does escape a
/// body propagates through `Test::run_one`'s post-call check to the entry
/// boundary — no per-behavior sink.
fn emit_one_test_freestanding(
    module: &mut ObjectModule,
    pointer: Type,
    test: (usize, &TestFn<'_>),
    shared: &SharedTestArtifacts<'_>,
    ids: (&HashMap<FnId, FuncId>, FuncId),
    regions: &HashMap<u32, StateRegion>,
) -> Result<FuncId, CodegenError> {
    let (index, test) = test;
    let (user_ids, alloc_target) = ids;
    let behavior = ActorBehavior {
        body: test.body,
        src: test.src,
        intrinsics: shared.intrinsics,
        dispatch: shared.dispatch,
        user_fns: shared.user_fns,
        asserts: shared.asserts,
        variants: shared.variants,
    };
    let mocks = test_mock_emits(test.mocks, shared.mock_states, regions);
    let symbol = format!("ck_test_behavior_{index}");
    emit_behavior_fn(
        module,
        pointer,
        &behavior,
        user_ids,
        &symbol,
        &mocks,
        super::raise::CrashSink::None,
        Some(alloc_target),
    )
}

/// Define the exported `ck_entry` for the freestanding test binary: walk the
/// driver-synthesized entry body ([`FreestandingTestEntry::entry`]) with the
/// per-test behavior ids resolvable, returning the summed failure count as the
/// `i64` word the hand-asm `_start` forwards. The LC10 boundary check reports
/// an escaped raise on stderr + exit 101 before the normal return.
fn define_freestanding_entry(
    module: &mut ObjectModule,
    pointer: Type,
    shared: &SharedTestArtifacts<'_>,
    entry: &FreestandingTestEntry<'_>,
    ids: (&HashMap<FnId, FuncId>, FuncId),
) -> Result<(), CodegenError> {
    let (entry_ids, alloc_target) = ids;
    let mut sig = module.make_signature();
    sig.returns.push(AbiParam::new(types::I64));
    let entry_id = module
        .declare_function(
            super::freestanding::FREESTANDING_ENTRY_SYMBOL,
            Linkage::Export,
            &sig,
        )
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let empty_mock = super::MockStateCx::default();
    let crash = super::raise::program_sink(
        super::raise::CrashSink::FreestandingMain,
        entry.entry,
        shared.user_fns,
    );
    let inputs = super::UnitMainBody {
        body: entry.entry,
        src: entry.src,
        intrinsics: shared.intrinsics,
        dispatch: shared.dispatch,
        user_fns: entry_ids,
        asserts: shared.asserts,
        variants: shared.variants,
        mem_types: entry.mem_types,
        pointer,
        mock: &empty_mock,
        crash,
        alloc_target: Some(alloc_target),
    };
    let mut ctx = module.make_context();
    ctx.func.signature = sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut fb = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let block = fb.create_block();
        fb.switch_to_block(block);
        fb.seal_block(block);
        let mut locals = super::LocalSlots::new();
        super::emit_cfg_body(
            &mut fb,
            module,
            &inputs,
            &mut locals,
            super::ReturnMode::ValueWord,
        )?;
        fb.finalize();
    }
    module
        .define_function(entry_id, &mut ctx)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    module.clear_context(&mut ctx);
    Ok(())
}

/// Build the test binary's `main`: for each emitted test, call
/// `ck_rt_run_test(name_ptr, name_len, behavior)` and accumulate its `i32`
/// result (1 = failed, 0 = passed); return the running sum as the exit code.
fn build_tests_main(
    module: &mut ObjectModule,
    ctx: &mut Context,
    fb_ctx: &mut FunctionBuilderContext,
    run_id: FuncId,
    tests: &[EmittedTest],
    pointer: Type,
) {
    let mut fb = FunctionBuilder::new(&mut ctx.func, fb_ctx);
    let entry = fb.create_block();
    fb.switch_to_block(entry);
    fb.seal_block(entry);

    let run_ref = module.declare_func_in_func(run_id, fb.func);
    let mut failures = fb.ins().iconst(types::I32, 0);
    for test in tests {
        let name_gv = module.declare_data_in_func(test.name_id, fb.func);
        let name_ptr = fb.ins().symbol_value(pointer, name_gv);
        let len = i64::try_from(test.name_len).unwrap_or(i64::MAX);
        let name_len = fb.ins().iconst(pointer, len);
        let behavior_ref = module.declare_func_in_func(test.behavior, fb.func);
        let behavior_ptr = fb.ins().func_addr(pointer, behavior_ref);
        let call = fb.ins().call(run_ref, &[name_ptr, name_len, behavior_ptr]);
        let result = fb.inst_results(call)[0];
        failures = fb.ins().iadd(failures, result);
    }
    fb.ins().return_(&[failures]);
    fb.finalize();
}
