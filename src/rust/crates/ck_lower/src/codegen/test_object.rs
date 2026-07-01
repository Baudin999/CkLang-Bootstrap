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

use ck_hir::FnId;

use crate::floor_ir;

use super::mock_state::{
    MockRegionEmit, MockStateCx, MockStateInput, StateRegion, build_region, op_body_cx,
};
use super::{
    ActorBehavior, AssertOps, CodegenError, IntrinsicTargets, OpDispatch, UserFn, VariantTags,
    emit_behavior_fn, host_isa, user_fn,
};

/// The floor symbol a test binary's `main` calls per `test fn` to run it as a
/// test actor and emit its lifecycle + assert observations (P2.1). Defined by
/// `ck_rt`'s static library (`ck_rt::assert::ck_rt_run_test`); imported here and
/// resolved against `libck_rt.a` at link time.
const RUN_TEST_SYMBOL: &str = "ck_rt_run_test";

/// One discovered top-level `test fn` ready for codegen: its display name, the
/// lowered Floor IR of its body, that body's source, and the resolution maps its
/// calls flow through (the same shape [`ActorBehavior`] carries). Each test fn
/// lowers to its own local behavior function the test binary's `main` runs via
/// the floor's `ck_rt_run_test`.
pub struct TestFn<'a> {
    /// The test's display name (its `fn` name).
    pub name: &'a str,
    /// The lowered Floor IR of the test's block body.
    pub body: &'a floor_ir::Body,
    /// The body's source text, for recovering literal values from spans.
    pub src: &'a str,
    /// Which callee `FnId`s are floor intrinsics and their `(module, op)` names.
    pub intrinsics: &'a IntrinsicTargets,
    /// Compile-time DI for any interface op the body calls.
    pub dispatch: &'a OpDispatch,
    /// The transitively-reachable user functions the body calls.
    pub user_fns: &'a [UserFn<'a>],
    /// The ambient `Assert::*` op ids the body calls (P2.1).
    pub asserts: AssertOps,
    /// The bare-variant discriminant map (P2.3): each `data` variant's own
    /// `TypeId` to its integer tag.
    pub variants: &'a VariantTags,
    /// The mocked effects this test names as parameters whose bundled mock
    /// carries an initialized `state { }` region (E3). Each drives a per-effect
    /// global handle, a region init at test entry, and the field access the test
    /// body (`s.field`) and the mock op bodies (bare siblings) read through.
    pub mock_states: &'a [MockStateInput<'a>],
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
pub fn emit_tests_object(tests: &[TestFn<'_>]) -> Result<Vec<u8>, CodegenError> {
    let isa = host_isa()?;
    let pointer = isa.pointer_type();
    let object_builder = ObjectBuilder::new(isa, "ck_program", default_libcall_names())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut module = ObjectModule::new(object_builder);

    // `i32 ck_rt_run_test(const u8 *name, usize len, void (*behavior)())`.
    let mut run_sig = module.make_signature();
    run_sig.params.push(AbiParam::new(pointer));
    run_sig.params.push(AbiParam::new(pointer));
    run_sig.params.push(AbiParam::new(pointer));
    run_sig.returns.push(AbiParam::new(types::I32));
    let run_id = module
        .declare_function(RUN_TEST_SYMBOL, Linkage::Import, &run_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    let mut emitted = Vec::with_capacity(tests.len());
    for (index, test) in tests.iter().enumerate() {
        emitted.push(emit_one_test(&mut module, pointer, index, test)?);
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

/// Lower one `test fn`: emit its reachable user functions, its behavior function
/// (a unique local symbol), and its embedded name data symbol.
fn emit_one_test(
    module: &mut ObjectModule,
    pointer: Type,
    index: usize,
    test: &TestFn<'_>,
) -> Result<EmittedTest, CodegenError> {
    // E3: lay out each mocked effect's state region (declares its global handle),
    // then bind each mock op fn to its effect's field access before emitting the
    // user fns; the op cx is fully owned (no borrow of the regions).
    let regions = build_regions(module, pointer, test.mock_states)?;
    let op_cx = build_op_cx(test.mock_states, &regions);
    let user_ids = user_fn::emit_user_fns(
        module,
        pointer,
        test.user_fns,
        (test.intrinsics, test.dispatch, test.asserts, test.variants),
        &op_cx,
    )?;
    let behavior = ActorBehavior {
        body: test.body,
        src: test.src,
        intrinsics: test.intrinsics,
        dispatch: test.dispatch,
        user_fns: test.user_fns,
        asserts: test.asserts,
        variants: test.variants,
    };
    let mocks = mock_emits(test.mock_states, regions);
    let symbol = format!("ck_test_behavior_{index}");
    let behavior_id = emit_behavior_fn(module, pointer, &behavior, &user_ids, &symbol, &mocks)?;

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

/// Lay out every mocked effect's state region (E3), in `mock_states` order —
/// each declares its per-effect global base-pointer handle and computes the
/// record-style field layout from the field initializers.
fn build_regions(
    module: &mut ObjectModule,
    pointer: Type,
    mock_states: &[MockStateInput<'_>],
) -> Result<Vec<StateRegion>, CodegenError> {
    mock_states
        .iter()
        .map(|input| build_region(module, pointer, input))
        .collect()
}

/// The op-body field access cx per mock op / seed fn (E3 read + E4 mutate): each
/// of an effect's op fns *and* `seed fn`s reads/mutates that effect's state
/// fields as bare siblings, so each maps to that region's [`op_body_cx`]. Fully
/// owned (clones the `Rc` slot layout), so the regions are free to move into the
/// region-init emits afterward.
fn build_op_cx(
    mock_states: &[MockStateInput<'_>],
    regions: &[StateRegion],
) -> HashMap<FnId, MockStateCx> {
    let mut op_cx = HashMap::new();
    for (input, region) in mock_states.iter().zip(regions) {
        for &fn_id in input.op_fns.iter().chain(&input.seed_fns) {
            op_cx.insert(fn_id, op_body_cx(region));
        }
    }
    op_cx
}

/// Pair each laid-out region with its test-body access info — the param local it
/// projects through and its field initializers (for the entry init) — moving the
/// regions into the [`MockRegionEmit`]s the behavior fn consumes.
fn mock_emits<'a>(
    mock_states: &'a [MockStateInput<'a>],
    regions: Vec<StateRegion>,
) -> Vec<MockRegionEmit<'a>> {
    mock_states
        .iter()
        .zip(regions)
        .map(|(input, region)| MockRegionEmit {
            region,
            param_local: input.param_local,
            fields: &input.fields,
            seed_fns: &input.seed_fns,
        })
        .collect()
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
