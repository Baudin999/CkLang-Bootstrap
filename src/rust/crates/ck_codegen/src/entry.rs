//! The **entry-object emitters** — the two whole-binary emits the driver
//! calls for a `fn main` program on the libc + `ck_rt` link path, split out of
//! the codegen root ([`super`]) to keep it under the per-crate file-LoC cap
//! (R3; pure relocation at LC4). [`emit_object`] serves the `-> Int`
//! literal/arith entry; [`emit_fn_main_object`] the `-> Unit` `fn main` whose
//! body walks the shared mechanical CFG emit ([`super::emit_cfg_body`]). Both
//! import the two `ck_rt` floor symbols (`ck_rt_boot` / `ck_rt_exit_code`);
//! the freestanding twin lives in [`super::freestanding`].

use std::collections::HashMap;

use cranelift_codegen::Context;
use cranelift_codegen::ir::{AbiParam, InstBuilder, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use ck_lower::floor_ir;

use super::mock_state::MockStateCx;
use super::{
    AssertOps, CodegenError, IntrinsicTargets, LocalSlots, MemTypes, OpDispatch, ReturnMode,
    UnitMainBody, UserFn, VariantTags, emit_cfg_body, host_isa, user_fn, value,
};

/// The floor symbol the emitted `main` calls with the program's result. Defined
/// by `ck_rt`'s static library (`ck_rt::entry::ck_rt_exit_code`); imported here.
const EXIT_SYMBOL: &str = "ck_rt_exit_code";

/// The floor boot hook the emitted `main` calls before the program body (slice
/// F4): it emits the stub `TestStarted` so the meta channel is provably alive.
/// Defined by `ck_rt`'s static library (`ck_rt::entry::ck_rt_boot`); imported
/// here and resolved against `libck_rt.a` at link time, like [`EXIT_SYMBOL`].
const BOOT_SYMBOL: &str = "ck_rt_boot";

/// Lower one typed [`floor_ir::Body`] to a native host object file, returning
/// the object bytes — the `-> Int` literal/arith entry (`main` hands its value
/// to the floor's `ck_rt_exit_code`).
///
/// # Errors
/// Returns [`CodegenError::Unsupported`] for a body outside this entry's frame
/// (a straight-line value body), or [`CodegenError::Backend`] if Cranelift
/// fails to build the ISA or object.
pub fn emit_object(body: &floor_ir::Body) -> Result<Vec<u8>, CodegenError> {
    let isa = host_isa()?;
    let object_builder = ObjectBuilder::new(isa, "ck_program", default_libcall_names())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut module = ObjectModule::new(object_builder);

    let mut exit_sig = module.make_signature();
    exit_sig.params.push(AbiParam::new(types::I64));
    exit_sig.returns.push(AbiParam::new(types::I32));
    let exit_id = module
        .declare_function(EXIT_SYMBOL, Linkage::Import, &exit_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    // `void ck_rt_boot(void)` — the floor's boot hook, no params, no returns.
    let boot_sig = module.make_signature();
    let boot_id = module
        .declare_function(BOOT_SYMBOL, Linkage::Import, &boot_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    let mut main_sig = module.make_signature();
    main_sig.returns.push(AbiParam::new(types::I32));
    let main_id = module
        .declare_function("main", Linkage::Export, &main_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    let mut ctx = module.make_context();
    ctx.func.signature = main_sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    build_main(&mut module, &mut ctx, &mut fb_ctx, (boot_id, exit_id), body)?;
    module
        .define_function(main_id, &mut ctx)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    module.clear_context(&mut ctx);

    module
        .finish()
        .emit()
        .map_err(|e| CodegenError::Backend(e.to_string()))
}

/// Emit the body of the `-> Int` literal/arith `main`: call the floor's
/// `ck_rt_boot` (the F4 stub meta emit), compute the program's `Int` value (a
/// straight-line value body — one Floor block returning a value), hand it to
/// the floor's `ck_rt_exit_code`, and return that exit status. `floor_ids` is
/// `(boot_id, exit_id)` — the two imported floor symbols.
fn build_main(
    module: &mut ObjectModule,
    ctx: &mut Context,
    fb_ctx: &mut FunctionBuilderContext,
    floor_ids: (FuncId, FuncId),
    body: &floor_ir::Body,
) -> Result<(), CodegenError> {
    let (boot_id, exit_id) = floor_ids;
    let mut fb = FunctionBuilder::new(&mut ctx.func, fb_ctx);
    let entry = fb.create_block();
    fb.switch_to_block(entry);
    fb.seal_block(entry);

    // Boot hook first: the meta channel is alive before the program body runs.
    let boot_ref = module.declare_func_in_func(boot_id, fb.func);
    fb.ins().call(boot_ref, &[]);

    let value = body
        .value_root()
        .ok_or_else(|| CodegenError::Unsupported(body.block(body.entry()).span))?;
    let result = value::emit_value(&mut fb, body, value)?;
    let exit_ref = module.declare_func_in_func(exit_id, fb.func);
    let call = fb.ins().call(exit_ref, &[result]);
    let code = fb.inst_results(call)[0];
    fb.ins().return_(&[code]);
    fb.finalize();
    Ok(())
}

/// Emit a host object whose `main` boots the floor, runs a `-> Unit` `fn main`'s
/// body for its effects, then exits `0` — the source-driven stdout path.
///
/// `body` is the lowered Floor IR of `main`'s block; `src` is its source text
/// (assert predicate text is recovered from spans); `intrinsics` identifies
/// which callee `FnId`s are floor intrinsics; `dispatch` resolves an *interface*
/// op callee (`Log::info` → [`Resolution::Op`]) to the provider `FnId` the
/// driver's compile-time tree-search bound it to. The synthesized `main` calls
/// `ck_rt_boot` first (the F4 meta channel), walks the body's Floor CFG
/// mechanically, and exits through `ck_rt_exit_code(0)` at each `Return`.
///
/// # Errors
/// [`CodegenError::Unsupported`] for a body form outside the emitted frame, or
/// [`CodegenError::Backend`] if Cranelift fails.
#[allow(clippy::too_many_arguments)] // FS4: the libc `fn main` emit's inputs are irreducible — the body, its source, the three codegen resolution maps, the assert ops, the variant tags, and the turbofish widths.
pub fn emit_fn_main_object(
    body: &floor_ir::Body,
    src: &str,
    intrinsics: &IntrinsicTargets,
    dispatch: &OpDispatch,
    user_fns: &[UserFn<'_>],
    asserts: AssertOps,
    variants: &VariantTags,
    mem_types: &MemTypes,
) -> Result<Vec<u8>, CodegenError> {
    let isa = host_isa()?;
    let pointer = isa.pointer_type();
    let object_builder = ObjectBuilder::new(isa, "ck_program", default_libcall_names())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut module = ObjectModule::new(object_builder);

    // Emit the reachable user functions (S1) before `main`, so its body can call
    // them by id.
    let user_ids = user_fn::emit_user_fns(
        &mut module,
        pointer,
        user_fns,
        (intrinsics, dispatch, asserts, variants, mem_types),
        &HashMap::new(),
        // The libc `fn main` path keeps the `ck_rt` leaves until FS8.
        None,
    )?;

    let (boot_id, exit_id) = declare_floor_entry(&mut module)?;

    let mut main_sig = module.make_signature();
    main_sig.returns.push(AbiParam::new(types::I32));
    let main_id = module
        .declare_function("main", Linkage::Export, &main_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    let mut ctx = module.make_context();
    ctx.func.signature = main_sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    let empty_mock = MockStateCx::default();
    build_unit_main(
        &mut module,
        &mut ctx,
        &mut fb_ctx,
        (boot_id, exit_id),
        &UnitMainBody {
            body,
            src,
            intrinsics,
            dispatch,
            user_fns: &user_ids,
            asserts,
            variants,
            mem_types,
            pointer,
            mock: &empty_mock,
            // LC10: report an unhandled raise via `ck_rt_main_crash`.
            crash: super::raise::program_sink(super::raise::CrashSink::LibcMain, body, user_fns),
            alloc_target: None,
        },
    )?;
    module
        .define_function(main_id, &mut ctx)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    module.clear_context(&mut ctx);

    module
        .finish()
        .emit()
        .map_err(|e| CodegenError::Backend(e.to_string()))
}

/// Declare the two imported floor entry symbols a `fn main` binary calls, and
/// return their `(boot_id, exit_id)`: `void ck_rt_boot(void)` (the F4 meta-channel
/// boot hook) and `i32 ck_rt_exit_code(i64)` (turns the program value into the
/// process exit status). Both are `Linkage::Import`, resolved against `libck_rt.a`
/// at link time.
fn declare_floor_entry(module: &mut ObjectModule) -> Result<(FuncId, FuncId), CodegenError> {
    let boot_sig = module.make_signature();
    let boot_id = module
        .declare_function(BOOT_SYMBOL, Linkage::Import, &boot_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut exit_sig = module.make_signature();
    exit_sig.params.push(AbiParam::new(types::I64));
    exit_sig.returns.push(AbiParam::new(types::I32));
    let exit_id = module
        .declare_function(EXIT_SYMBOL, Linkage::Import, &exit_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    Ok((boot_id, exit_id))
}

/// Build the body of a `fn main` binary's `main`: call `ck_rt_boot`, then walk
/// the Floor CFG mechanically; each `Return` exits through `ck_rt_exit_code(0)`.
/// `floor_ids` is `(boot_id, exit_id)` — the two imported floor symbols.
fn build_unit_main(
    module: &mut ObjectModule,
    ctx: &mut Context,
    fb_ctx: &mut FunctionBuilderContext,
    floor_ids: (FuncId, FuncId),
    inputs: &UnitMainBody<'_>,
) -> Result<(), CodegenError> {
    let (boot_id, exit_id) = floor_ids;
    let mut fb = FunctionBuilder::new(&mut ctx.func, fb_ctx);
    let entry = fb.create_block();
    fb.switch_to_block(entry);
    fb.seal_block(entry);

    let boot_ref = module.declare_func_in_func(boot_id, fb.func);
    fb.ins().call(boot_ref, &[]);

    // `fn main` takes no parameters, so its local slot map starts empty; `let`
    // statements and block-param binds populate it as the walk proceeds.
    let mut locals = LocalSlots::new();
    emit_cfg_body(
        &mut fb,
        module,
        inputs,
        &mut locals,
        ReturnMode::UnitExit(exit_id),
    )?;
    fb.finalize();
    Ok(())
}
