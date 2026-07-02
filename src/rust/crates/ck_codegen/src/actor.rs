//! Actor-binary object emission (order-5a) — split out of the codegen root so it
//! stays under the file-LoC cap (R3).
//!
//! Where [`super::emit_object`] / [`super::emit_fn_main_object`] emit a `fn main`
//! binary and [`super::test_object`] a test binary, [`emit_actor_object`] emits an
//! actor binary: a synthesized `main` that embeds the actor `name`, lowers the
//! actor's `spawn` block into a separate `extern "C"` behavior function (the same
//! effect walk a `-> Unit` `fn main` uses, [`super::emit_effect`]), and calls the
//! floor's `ck_rt_run_actor(name_ptr, name_len, behavior_ptr)` to boot the
//! supervisor and run it. The whole path shares the `fn main` machinery — user-fn
//! emission, the effect-dispatch walk, argument/string materialization — so it
//! stays free of any `ck_resolve` dependency (`ck_lower ↛ ck_resolve`): the driver
//! hands the resolution maps down through [`ActorBehavior`].

use std::collections::HashMap;

use cranelift_codegen::Context;
use cranelift_codegen::ir::{AbiParam, InstBuilder, Type, types};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use ck_hir::FnId;

use ck_lower::floor_ir;

use super::{
    AssertOps, CodegenError, EMPTY_MEM_TYPES, IntrinsicTargets, LocalSlots, OpDispatch, ReturnMode,
    UnitMainBody, UserFn, VariantTags, host_isa, mock_state, user_fn,
};

/// The floor symbol an *actor* binary's `main` calls to boot the supervisor and
/// run the declared actor (order-5a). Defined by `ck_rt`'s static library
/// (`ck_rt::entry::ck_rt_run_actor`); imported here and resolved against
/// `libck_rt.a` at link time.
const RUN_ACTOR_SYMBOL: &str = "ck_rt_run_actor";

/// The local symbol the actor binary's `spawn` behavior lowers to: a no-arg,
/// no-return `extern "C"` function the synthesized `main` passes by address to
/// `ck_rt_run_actor`, which calls it between the actor's spawn and despawn.
/// `Linkage::Local`, so it never clashes across binaries.
const BEHAVIOR_SYMBOL: &str = "ck_actor_behavior";

/// The actor `spawn` body to lower into the behavior function, alongside the
/// maps its intrinsic/interface calls resolve through — the same inputs the
/// `fn main` emit takes ([`super::emit_fn_main_object`]). The driver builds them
/// as it does for `fn main`, then hands them here so `ck_lower` stays free of any
/// `ck_resolve` dependency.
pub struct ActorBehavior<'a> {
    /// The lowered Floor IR of the actor's `spawn` block.
    pub body: &'a floor_ir::Body,
    /// The `spawn` body's source text, for recovering literal values from spans.
    pub src: &'a str,
    /// Which callee `FnId`s are floor intrinsics and their `(module, op)` names.
    pub intrinsics: &'a IntrinsicTargets,
    /// Compile-time DI: each interface op the body calls bound to a provider `fn`.
    pub dispatch: &'a OpDispatch,
    /// The transitively-reachable user functions the body calls, each emitted as
    /// its own local Cranelift function (S1). Empty when the body calls only
    /// intrinsic leaves (the pre-S1 shape).
    pub user_fns: &'a [UserFn<'a>],
    /// The ambient `Assert::*` op ids codegen lowers to the floor soft-assert
    /// leaf (P2.1). Empty for a body that calls no `Assert::*`.
    pub asserts: AssertOps,
    /// The bare-variant discriminant map (P2.3): each `data` variant's own
    /// `TypeId` to its integer tag. Empty for a body that references no variant.
    pub variants: &'a VariantTags,
}

/// Emit a host object whose `main` boots the floor and runs the actor `name` —
/// the order-5a actor-entry path (`substrate-and-supervisor.md`). The
/// synthesized `main` embeds `name` as a read-only data symbol and calls the
/// floor's `ck_rt_run_actor` with `(name_ptr, name_len, behavior_ptr)`, returning
/// that call's `i32` exit status.
///
/// `behavior` is the actor's `spawn` body: `Some` lowers it into a separate
/// `extern "C"` function ([`BEHAVIOR_SYMBOL`], no args, no return) whose body
/// runs the spawn's effects (reusing the `fn main` effect walk), and `main`
/// passes that function's address as the third argument; `None` (an empty/absent
/// `spawn` — the order-5a trivial behavior) passes a null pointer. The
/// literal/arith `fn main` path stays in [`super::emit_object`], untouched.
///
/// # Errors
/// [`CodegenError::Unsupported`] / [`CodegenError::StrLiteral`] for a `spawn` body
/// outside the effect-walk frame, or [`CodegenError::Backend`] if Cranelift fails.
pub fn emit_actor_object(
    name: &str,
    behavior: Option<ActorBehavior<'_>>,
) -> Result<Vec<u8>, CodegenError> {
    let isa = host_isa()?;
    let pointer = isa.pointer_type();
    let object_builder = ObjectBuilder::new(isa, "ck_program", default_libcall_names())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut module = ObjectModule::new(object_builder);

    // `i32 ck_rt_run_actor(const u8 *name, usize len, void (*behavior)())` —
    // name pointer + length, then a nullable behavior function pointer.
    let mut run_sig = module.make_signature();
    run_sig.params.push(AbiParam::new(pointer));
    run_sig.params.push(AbiParam::new(pointer));
    run_sig.params.push(AbiParam::new(pointer));
    run_sig.returns.push(AbiParam::new(types::I32));
    let run_id = module
        .declare_function(RUN_ACTOR_SYMBOL, Linkage::Import, &run_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    // The actor name as a private read-only data symbol the entry reads via
    // `(ptr, len)`; `Linkage::Local`, so it never clashes across binaries.
    let name_id = module
        .declare_data("ck_actor_name", Linkage::Local, false, false)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut name_data = DataDescription::new();
    name_data.define(name.as_bytes().to_vec().into_boxed_slice());
    module
        .define_data(name_id, &name_data)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    // Emit the reachable user functions (S1), then lower the `spawn` body into
    // its own function referencing them — if a behavior is present at all.
    let behavior_id = emit_actor_behavior(&mut module, pointer, behavior)?;

    let mut main_sig = module.make_signature();
    main_sig.returns.push(AbiParam::new(types::I32));
    let main_id = module
        .declare_function("main", Linkage::Export, &main_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    let mut ctx = module.make_context();
    ctx.func.signature = main_sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    build_actor_main(
        &mut module,
        &mut ctx,
        &mut fb_ctx,
        (run_id, name_id, name.len()),
        behavior_id,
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

/// Lower an actor's `spawn` body into the separate `extern "C"` behavior function
/// [`BEHAVIOR_SYMBOL`] (no params, no return), whose body is the same effect walk
/// a `-> Unit` `fn main` uses ([`emit_effect`]) — each call lowers to a floor
/// symbol call (e.g. `ck_rt_write_stdout`) — then returns. Returns the func id.
/// Emit an actor's `spawn` behavior (if any): lower its reachable user functions
/// (S1), then its body into [`BEHAVIOR_SYMBOL`]. `None` for a trivial (empty /
/// absent) `spawn` — the order-5a null-pointer behavior.
fn emit_actor_behavior(
    module: &mut ObjectModule,
    pointer: Type,
    behavior: Option<ActorBehavior<'_>>,
) -> Result<Option<FuncId>, CodegenError> {
    let Some(b) = behavior else {
        return Ok(None);
    };
    let user_ids = user_fn::emit_user_fns(
        module,
        pointer,
        b.user_fns,
        (
            b.intrinsics,
            b.dispatch,
            b.asserts,
            b.variants,
            &EMPTY_MEM_TYPES,
        ),
        &HashMap::new(),
        // The actor path keeps the `ck_rt` leaves until FS8 — no retarget.
        None,
    )?;
    // LC10: a behavior that may raise reports an unhandled raise through the
    // `ck_rt_actor_crash` upcall (the supervisor flips the despawn to
    // `Crashed` and the run exits nonzero); a raise-free behavior keeps
    // `None` (byte-identical emit).
    let crash =
        super::raise::program_sink(super::raise::CrashSink::ActorBehavior, b.body, b.user_fns);
    Ok(Some(emit_behavior_fn(
        module,
        pointer,
        &b,
        &user_ids,
        BEHAVIOR_SYMBOL,
        &[],
        crash,
        None,
    )?))
}

/// Lower a `spawn`/test behavior body into the local `extern "C"` function
/// `symbol` (no params, no return): initialize each mocked effect's state region
/// (E3), run its `seed fn`s (E4), then walk the body for effect and return. Shared
/// with [`super::test_object`] (each `test fn` is one behavior function).
#[allow(clippy::too_many_arguments)] // FS-test grew the codegen-tier alloc retarget beside the LC10 crash sink; both are per-path facts of the one behavior emit.
pub(super) fn emit_behavior_fn(
    module: &mut ObjectModule,
    pointer: Type,
    behavior: &ActorBehavior<'_>,
    user_fns: &HashMap<FnId, FuncId>,
    symbol: &str,
    mocks: &[mock_state::MockRegionEmit<'_>],
    crash: super::raise::CrashSink,
    alloc_target: Option<FuncId>,
) -> Result<FuncId, CodegenError> {
    let sig = module.make_signature();
    let func_id = module
        .declare_function(symbol, Linkage::Local, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    // E3: the whole-region access for each mocked effect param this test names —
    // so `s.field` in the body projects the region through its global handle.
    let cx = mock_state::test_body_cx(mocks);
    let inputs = UnitMainBody {
        body: behavior.body,
        src: behavior.src,
        intrinsics: behavior.intrinsics,
        dispatch: behavior.dispatch,
        user_fns,
        asserts: behavior.asserts,
        variants: behavior.variants,
        mem_types: &EMPTY_MEM_TYPES,
        pointer,
        mock: &cx,
        crash,
        alloc_target,
    };
    let mut ctx = module.make_context();
    ctx.func.signature = sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    {
        let mut fb = FunctionBuilder::new(&mut ctx.func, &mut fb_ctx);
        let entry = fb.create_block();
        fb.switch_to_block(entry);
        fb.seal_block(entry);
        // The `spawn`/test behavior has no parameters, so its local slot map is
        // empty. Initialize each mock's state region first (E3): allocate + fill
        // from its `state { }` initializers, so every later read sees fresh state.
        let mut locals = LocalSlots::new();
        for m in mocks {
            mock_state::init_region(&mut fb, module, pointer, &m.region, m.fields, alloc_target)?;
        }
        // E4: run each mock's `seed fn`s once, after every region is initialized
        // and before the test body — setup-only, the test never calls them
        // (`seed_keyword` / `mock_testing_model`). A seed takes no arguments and
        // returns Unit, so its call passes and discards nothing.
        for m in mocks {
            for &seed in m.seed_fns {
                let seed_ref = module.declare_func_in_func(user_fns[&seed], fb.func);
                fb.ins().call(seed_ref, &[]);
            }
        }
        super::emit_cfg_body(&mut fb, module, &inputs, &mut locals, ReturnMode::UnitVoid)?;
        fb.finalize();
    }
    module
        .define_function(func_id, &mut ctx)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    module.clear_context(&mut ctx);
    Ok(func_id)
}

/// Build the body of an actor binary's `main`: materialize the embedded name
/// symbol's address and (when present) the behavior function's address, pass
/// `(name_ptr, name_len, behavior_ptr)` to the imported `ck_rt_run_actor`, and
/// return its `i32` result. `behavior_id` is the lowered `spawn` function (or
/// `None` for a trivial behavior → a null pointer).
fn build_actor_main(
    module: &mut ObjectModule,
    ctx: &mut Context,
    fb_ctx: &mut FunctionBuilderContext,
    parts: (FuncId, DataId, usize),
    behavior_id: Option<FuncId>,
    pointer: Type,
) {
    let (run_id, name_id, name_len) = parts;
    let mut fb = FunctionBuilder::new(&mut ctx.func, fb_ctx);
    let entry = fb.create_block();
    fb.switch_to_block(entry);
    fb.seal_block(entry);

    let name_gv = module.declare_data_in_func(name_id, fb.func);
    let name_ptr = fb.ins().symbol_value(pointer, name_gv);
    let len = i64::try_from(name_len).unwrap_or(i64::MAX);
    let name_len_val = fb.ins().iconst(pointer, len);

    // The lowered `spawn` function's address, or a null pointer (read as `None`).
    let behavior_ptr = match behavior_id {
        Some(id) => {
            let behavior_ref = module.declare_func_in_func(id, fb.func);
            fb.ins().func_addr(pointer, behavior_ref)
        }
        None => fb.ins().iconst(pointer, 0),
    };

    let run_ref = module.declare_func_in_func(run_id, fb.func);
    let call = fb
        .ins()
        .call(run_ref, &[name_ptr, name_len_val, behavior_ptr]);
    let code = fb.inst_results(call)[0];
    fb.ins().return_(&[code]);
    fb.finalize();
}
