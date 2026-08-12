//! Behavior-function emission — the shared "lower a body into a local
//! `extern \"C\"` fn" machinery the freestanding test binary uses for each
//! `test fn` body ([`super::test_object`]).
//!
//! Pre-FS8 this file also emitted the libc **actor binary** (a synthesized
//! `main` calling `ck_rt_run_actor`); that path died with the `ck_rt` crate —
//! an actor entry is now the driver-composed freestanding `ck_entry` calling
//! the lowered CkLang `Supervisor::run` (FS7a/FS8). What remains is the
//! behavior-fn emitter and its input bundle ([`ActorBehavior`]), which stays
//! free of any `ck_resolve` dependency: the driver hands the resolution maps
//! down.

use std::collections::HashMap;

use cranelift_codegen::ir::{InstBuilder, Type};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use ck_hir::FnId;

use ck_lower::floor_ir;

use super::{
    AssertOps, CodegenError, EMPTY_MEM_TYPES, IntrinsicReshape, IntrinsicTargets, LocalSlots,
    OpDispatch, ReturnMode, UnitMainBody, UserFn, VariantTags, mock_state,
};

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
    /// The intrinsic-body operand reshape map: a `spawn`/test body may call a
    /// reshaping leaf (`Floor::address_at`) directly over a region, so it threads
    /// the real reshape rather than the empty one.
    pub reshape: &'a IntrinsicReshape,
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
        // An actor behavior body is never a stamp (its widths are the plain
        // `(span, None)` entries — here always empty).
        active_fn: None,
        reshape: behavior.reshape,
        pointer,
        mock: &cx,
        ticks: None, // the ONE recurrence is the program entry's
        crash,
        alloc_target,
        // An actor behavior fn returns void — no wide by-value return area.
        ret_area: None,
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
