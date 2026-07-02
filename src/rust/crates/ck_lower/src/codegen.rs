//! The `Floor IR → Cranelift IR → object` pass — F2's backend.
//!
//! [`emit_object`] walks a [`floor_ir::Body`] and emits a native host object
//! file (ELF on Linux) via Cranelift. The F2 frame is intentionally tiny: an
//! `Int` literal lowers to one `iconst`, and `+` / `-` / `*` over `Int` operands
//! lower to `iadd` / `isub` / `imul`. No overflow trap yet — silent CPU wrap at
//! F2; the trap-on-overflow discipline lands with the unhappy-path slice (R5).
//! Calls, control flow, locals, and strings are out of frame and lower to a
//! [`CodegenError::Unsupported`].
//!
//! **Entry shape.** The emitted function is the process `main` (C ABI, returns
//! `i32`): it computes the program's `Int` value and tail-calls the floor's
//! `ck_rt_exit_code` (an *imported* symbol resolved at link time against the
//! `ck_rt` static library) to turn that value into the exit status. The driver
//! ([`ck_driver`]) links the object against `libck_rt.a`. See
//! `docs/impl/lowering/01-cranelift-emit.md`.
//!
//! A literal's *value* is not carried on the [`floor_ir::ExprKind::Lit`] node
//! (mirroring the HIR — see [`ck_hir::Lit`]); it is recovered from the node's
//! source span, so `emit_object` takes the body's source text alongside it.

use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

use cranelift_codegen::Context;
use cranelift_codegen::ir::{AbiParam, InstBuilder, Type, Value, types};
use cranelift_codegen::isa::OwnedTargetIsa;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use ck_hir::{FnId, ItemRef, LocalId};
use ck_span::Span;

use crate::floor_ir::{self, ExprId, ExprKind, Lit, Resolution, StmtKind, UnOp};

mod assert;
mod binding;
mod call;
mod concat;
mod freestanding;
mod list;
mod match_expr;
mod mock_state;
mod record;
mod resolution;
mod strings;
mod test_object;
mod user_fn;

pub use freestanding::{emit_fn_main_object_freestanding, fn_main_is_freestanding};
pub use mock_state::{ElemField, ElemLayout, MockField, MockStateInput, ScalarKind};
pub use resolution::{AssertOps, IntrinsicTargets, MemTypes, OpDispatch, VariantTags};
pub use test_object::{SharedTestArtifacts, TestFn, TestMock, emit_tests_object};
pub use user_fn::UserFn;

use mock_state::MockStateCx;

use concat::emit_arg;

/// A per-body map from a resolved body-local ([`LocalId`]) to the Cranelift
/// value list it currently holds. A `String` local is the `(ptr, len)` pair (two
/// values); an `Int` local one `i64`. Populated when a user function's parameters
/// are bound to its entry-block params, and read by the `Ref`-to-local arg path.
pub(crate) type LocalSlots = HashMap<LocalId, Vec<Value>>;

/// The empty [`MemTypes`] map every body that touches no `Memory` machine-op leaf
/// threads (`'static`, so one instance backs the actor / test / mock-init paths
/// regardless of lifetime). Only the FS4 `fn main` memory path threads a
/// populated map (built by the driver).
static EMPTY_MEM_TYPES: LazyLock<resolution::MemTypes> = LazyLock::new(resolution::MemTypes::new);

/// The floor symbol the emitted `main` calls with the program's result. Defined
/// by `ck_rt`'s static library (`ck_rt::entry::ck_rt_exit_code`); imported here.
const EXIT_SYMBOL: &str = "ck_rt_exit_code";

/// The floor boot hook the emitted `main` calls before the program body (slice
/// F4): it emits the stub `TestStarted` so the meta channel is provably alive.
/// Defined by `ck_rt`'s static library (`ck_rt::entry::ck_rt_boot`); imported
/// here and resolved against `libck_rt.a` at link time, like [`EXIT_SYMBOL`].
const BOOT_SYMBOL: &str = "ck_rt_boot";

/// The floor symbol an *actor* binary's `main` calls to boot the supervisor and
/// run the declared actor (order-5a). Defined by `ck_rt`'s static library
/// (`ck_rt::entry::ck_rt_run_actor`); imported here and resolved against
/// `libck_rt.a` at link time like [`EXIT_SYMBOL`].
const RUN_ACTOR_SYMBOL: &str = "ck_rt_run_actor";

/// The local symbol the actor binary's `spawn` behavior lowers to: a no-arg,
/// no-return `extern "C"` function the synthesized `main` passes by address to
/// `ck_rt_run_actor`, which calls it between the actor's spawn and despawn.
/// `Linkage::Local`, so it never clashes across binaries.
const BEHAVIOR_SYMBOL: &str = "ck_actor_behavior";

/// A failure to lower a [`floor_ir::Body`] to a host object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodegenError {
    /// A Floor IR form outside the F2 frame (only `Int` literals and `+`/`-`/`*`
    /// over them lower today). Carries the offending node's source span.
    Unsupported(Span),
    /// An `Int` literal whose source text could not be read as a base-10 integer
    /// — the span did not index into `src`, or the slice was not an integer.
    IntLiteral(Span),
    /// A `String` literal whose source text could not be read — the span did not
    /// index into `src`, the slice was not quote-delimited, or it held an escape
    /// the conservative floor escape table does not recognize.
    StrLiteral(Span),
    /// Cranelift could not build the host ISA or assemble the object module.
    Backend(String),
}

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(span) => write!(f, "unsupported Floor IR form at {span:?}"),
            Self::IntLiteral(span) => write!(f, "unreadable Int literal at {span:?}"),
            Self::StrLiteral(span) => write!(f, "unreadable String literal at {span:?}"),
            Self::Backend(msg) => write!(f, "cranelift backend error: {msg}"),
        }
    }
}

impl std::error::Error for CodegenError {}

/// Lower one typed [`floor_ir::Body`] to a native host object file, returning the
/// object bytes. `src` is the body's source text, used to recover literal values
/// from their spans.
///
/// # Errors
/// Returns [`CodegenError::Unsupported`] for a Floor IR form outside the F2 frame,
/// [`CodegenError::IntLiteral`] for an `Int` literal whose span/text won't parse,
/// or [`CodegenError::Backend`] if Cranelift fails to build the ISA or object.
pub fn emit_object(body: &floor_ir::Body, src: &str) -> Result<Vec<u8>, CodegenError> {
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
    build_main(
        &mut module,
        &mut ctx,
        &mut fb_ctx,
        (boot_id, exit_id),
        body,
        src,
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

/// The actor `spawn` body to lower into the behavior function, alongside the
/// maps its intrinsic/interface calls resolve through — the same inputs the
/// `fn main` emit takes ([`emit_fn_main_object`]). The driver builds them as it
/// does for `fn main`, then hands them here so `ck_lower` stays free of any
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
/// literal/arith `fn main` path stays in [`emit_object`], untouched.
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
    )?;
    Ok(Some(emit_behavior_fn(
        module,
        pointer,
        &b,
        &user_ids,
        BEHAVIOR_SYMBOL,
        &[],
    )?))
}

fn emit_behavior_fn(
    module: &mut ObjectModule,
    pointer: Type,
    behavior: &ActorBehavior<'_>,
    user_fns: &HashMap<FnId, FuncId>,
    symbol: &str,
    mocks: &[mock_state::MockRegionEmit<'_>],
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
            mock_state::init_region(&mut fb, module, pointer, &m.region, m.fields)?;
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
        emit_effect(&mut fb, module, &inputs, &mut locals, inputs.body.root())?;
        fb.ins().return_(&[]);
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

/// Build the host ISA for the F2 backend: no optimization (the F1 frame has
/// nothing to optimize), position-independent so the default `cc` link works.
///
/// The target ISA feature flags (`has_sse41`, …) are enabled explicitly so
/// Cranelift **inlines** float rounding (`ceil`/`floor`/`trunc`/`nearest` →
/// `roundsd`, which needs SSE4.1) instead of emitting a `call` to a runtime
/// libcall for which there is no floor symbol. This is the primary mitigation
/// from `stdlib.md` §4 item 6 and prep for FS1's "no undefined symbols" gate:
/// every real x86-64 CPU and the Alpine container has SSE4.1, so enabling it is
/// safe and keeps the freestanding binary free of Cranelift-synthesized libcall
/// dependencies. Enabling on the *ISA* builder (an ISA feature flag) is distinct
/// from the shared `settings::Flags` above (`opt_level`, `is_pic`).
fn host_isa() -> Result<OwnedTargetIsa, CodegenError> {
    host_isa_with(true)
}

/// Build the host ISA with the shared F2 settings, `is_pic` chosen by the caller
/// (PIC for the libc-linked paths, non-PIC for the freestanding `-no-pie` path —
/// see [`freestanding`]). `has_sse41` is always enabled — the primary
/// `stdlib.md` §4.6 mitigation so Cranelift inlines float rounding instead of
/// emitting an unbacked libcall.
pub(super) fn host_isa_with(is_pic: bool) -> Result<OwnedTargetIsa, CodegenError> {
    let mut flags = settings::builder();
    flags
        .set("opt_level", "none")
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    flags
        .set("is_pic", if is_pic { "true" } else { "false" })
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut isa_builder =
        cranelift_native::builder().map_err(|e| CodegenError::Backend(e.to_owned()))?;
    isa_builder
        .enable("has_sse41")
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    isa_builder
        .finish(settings::Flags::new(flags))
        .map_err(|e| CodegenError::Backend(e.to_string()))
}

/// Emit the body of `main`: call the floor's `ck_rt_boot` (the F4 stub meta
/// emit), compute the program's `Int` result, hand it to the floor's
/// `ck_rt_exit_code`, and return that exit status. `floor_ids` is
/// `(boot_id, exit_id)` — the two imported floor symbols.
fn build_main(
    module: &mut ObjectModule,
    ctx: &mut Context,
    fb_ctx: &mut FunctionBuilderContext,
    floor_ids: (cranelift_module::FuncId, cranelift_module::FuncId),
    body: &floor_ir::Body,
    src: &str,
) -> Result<(), CodegenError> {
    let (boot_id, exit_id) = floor_ids;
    let mut fb = FunctionBuilder::new(&mut ctx.func, fb_ctx);
    let entry = fb.create_block();
    fb.switch_to_block(entry);
    fb.seal_block(entry);

    // Boot hook first: the meta channel is alive before the program body runs.
    let boot_ref = module.declare_func_in_func(boot_id, fb.func);
    fb.ins().call(boot_ref, &[]);

    let result = emit_value(&mut fb, body, src, body.root())?;
    let exit_ref = module.declare_func_in_func(exit_id, fb.func);
    let call = fb.ins().call(exit_ref, &[result]);
    let code = fb.inst_results(call)[0];
    fb.ins().return_(&[code]);
    fb.finalize();
    Ok(())
}

/// Recursively emit the Cranelift value of one Floor IR expression node. The F2
/// frame: `Int` literals (`iconst`), `+`/`-`/`*` over them, prefix `-`, and the
/// body's root `Block` (no statements yet — only a trailing value expression).
fn emit_value(
    fb: &mut FunctionBuilder,
    body: &floor_ir::Body,
    src: &str,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let node = body.expr(id);
    match &node.kind {
        ExprKind::Lit(Lit::Int) => Ok(fb.ins().iconst(types::I64, read_int(src, node.span)?)),
        ExprKind::BinaryOp { op, lhs, rhs } => {
            let l = emit_value(fb, body, src, *lhs)?;
            let r = emit_value(fb, body, src, *rhs)?;
            binding::apply_int_binop(fb, *op, (l, r), node.span)
        }
        ExprKind::UnaryOp {
            op: UnOp::Neg,
            operand,
        } => {
            let v = emit_value(fb, body, src, *operand)?;
            Ok(fb.ins().ineg(v))
        }
        ExprKind::Block { stmts, tail } if stmts.is_empty() => {
            let tail = tail.ok_or(CodegenError::Unsupported(node.span))?;
            emit_value(fb, body, src, tail)
        }
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}

/// Recover an `Int` literal's value from its source span (the value is not stored
/// on the node — see this module's docs).
fn read_int(src: &str, span: Span) -> Result<i64, CodegenError> {
    src.get(span.start.0 as usize..span.end.0 as usize)
        .and_then(|t| t.trim().parse::<i64>().ok())
        .ok_or(CodegenError::IntLiteral(span))
}

/// Emit a host object whose `main` boots the floor, runs a `-> Unit` `fn main`'s
/// body for its effects, then exits `0` — the first source-driven stdout path.
///
/// `body` is the lowered Floor IR of `main`'s block; `src` is its source text
/// (literal values are recovered from spans); `intrinsics` identifies which
/// callee `FnId`s are floor intrinsics; `dispatch` resolves an *interface* op
/// callee (`Log::info` → [`Resolution::Op`]) to the provider `FnId` the driver's
/// compile-time tree-search bound it to. The synthesized `main` mirrors
/// [`emit_object`]'s entry shape: it calls `ck_rt_boot` first (the F4 meta
/// channel), walks the body emitting each effectful call, and reuses
/// `ck_rt_exit_code` with `0` for the Unit result (a `-> Unit` main carries no
/// value to return as the status).
///
/// # Errors
/// [`CodegenError::Unsupported`] for a body form outside this slice's frame (only
/// a block of intrinsic calls), [`CodegenError::StrLiteral`] for an unreadable
/// `String` argument, or [`CodegenError::Backend`] if Cranelift fails.
#[allow(clippy::too_many_arguments)] // FS4: the libc `fn main` emit's inputs are irreducible — the body, its source, the four codegen resolution maps, and the turbofish width map.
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
    )?;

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

/// The body-side inputs `build_unit_main` threads into the effect walk: the
/// lowered body, its source text, the intrinsic table, and the host pointer type
/// (also `usize`'s Cranelift type). Grouped so the builder's parameter list stays
/// readable.
#[derive(Clone, Copy)]
pub(crate) struct UnitMainBody<'a> {
    body: &'a floor_ir::Body,
    src: &'a str,
    intrinsics: &'a IntrinsicTargets,
    dispatch: &'a OpDispatch,
    /// The discovered user functions' resolved handles mapped to their emitted
    /// Cranelift ids, so a `Call` to a user fn lowers to `call(FuncId, args)`.
    user_fns: &'a HashMap<FnId, FuncId>,
    /// The ambient `Assert::*` op ids codegen lowers directly (P2.1).
    asserts: AssertOps,
    /// The bare-variant discriminant map (P2.3).
    variants: &'a VariantTags,
    /// The turbofish type-width map (FS4): each `Memory` machine-op call-site's
    /// pinned `T`, keyed by callee span. Empty for a body with no `Memory` leaf.
    mem_types: &'a MemTypes,
    pointer: Type,
    /// The mock-state access for this body (E3): the region a test-fn effect
    /// param names, or the state field an op-body bare sibling ref names. Empty
    /// for every body that touches no mock state.
    mock: &'a MockStateCx,
}

/// Build the body of a `fn main` binary's `main`: call `ck_rt_boot`, walk the
/// body emitting each effectful intrinsic call, then return `ck_rt_exit_code(0)`.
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
    // bindings in the body populate it as the walk proceeds (R2a).
    let mut locals = LocalSlots::new();
    emit_effect(&mut fb, module, inputs, &mut locals, inputs.body.root())?;

    let exit_ref = module.declare_func_in_func(exit_id, fb.func);
    let zero = fb.ins().iconst(types::I64, 0);
    let call = fb.ins().call(exit_ref, &[zero]);
    let code = fb.inst_results(call)[0];
    fb.ins().return_(&[code]);
    fb.finalize();
    Ok(())
}

/// Emit one Floor IR expression for its **effect** (its value, if any, is
/// discarded — the Unit-main frame). The frame: a `Block` of effectful
/// statements and/or an effectful tail expression, each of which is an intrinsic
/// `Call`. Any other form is outside this slice's frame.
pub(super) fn emit_effect(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    id: ExprId,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(id);
    match &node.kind {
        ExprKind::Block { stmts, tail } => {
            for stmt in stmts {
                match &stmt.kind {
                    // `let <pat> = <expr>;` binds its value into the local slot map
                    // (R2a simple / R2c destructure); the tail reads the binder(s).
                    StmtKind::Let { binding, value } => {
                        let parts = (binding, *value, stmt.span);
                        binding::emit_let(fb, module, inputs, locals, parts)?;
                    }
                    StmtKind::Expr(e) => emit_effect(fb, module, inputs, locals, *e)?,
                    _ => return Err(CodegenError::Unsupported(stmt.span)),
                }
            }
            match tail {
                Some(t) => emit_effect(fb, module, inputs, locals, *t),
                None => Ok(()),
            }
        }
        // A call to a discovered **user** function routes to its emitted local
        // Cranelift function; every other call (a concrete provider `fn` or an
        // interface op) bottoms out in a floor intrinsic. One `Call` arm, no
        // special-casing on argument count.
        ExprKind::Call { callee, args } => {
            // Ambient `Assert::*` (soft) is special-cased before dispatch: it
            // carries no provider, so it lowers straight to the floor soft-assert
            // leaf (P2.1) rather than through `OpDispatch`.
            if let Some(result) =
                assert::try_emit(fb, module, inputs, locals, *callee, args, node.span)
            {
                return result;
            }
            // Both a direct user-fn call (`Resolution::Item`) and an interface op
            // the driver dispatched to a *user* fn — a bundled `test { }` mock
            // (E2) — route to the user-call path. An interface op dispatched to a
            // provider intrinsic instead falls through to `emit_intrinsic_call`.
            if let Some(fn_id) = user_fn_callee(inputs, *callee)
                && inputs.user_fns.contains_key(&fn_id)
            {
                return user_fn::emit_user_call(fb, module, inputs, locals, fn_id, args);
            }
            call::emit_intrinsic_call(fb, module, inputs, locals, *callee, args)
        }
        // A mock-state list mutation evaluated for effect (E4): `xs.append(e);`
        // / `xs.clear();` in a mock op or seed body. It yields no value — the
        // Unit-effect frame — so the walk discards its (absent) result.
        ExprKind::ListMutate { .. } => list::emit_list_mutate(fb, module, inputs, locals, id),
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}

/// Emit a body block for its **value** — the shape a value-returning user fn
/// (FS4's `roundtrip`) and a `-> Int` freestanding entry share: run every leading
/// statement (`let` bindings into `locals` per R2a, expression-statements for
/// effect), then emit the tail as a value. The value-carrying tail forms are a
/// value-position `match` (R2b, dispatched to [`match_expr`]) and the scalar forms
/// [`record::emit_scalar_value`] handles (a `Call`, a `Ref`-to-local, literal /
/// arithmetic). A non-block body emits directly as a value.
pub(super) fn emit_block_value(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let node = inputs.body.expr(id);
    if let ExprKind::Block { stmts, tail } = &node.kind {
        for stmt in stmts {
            match &stmt.kind {
                // `let <pat> = <expr>;` binds its value's word(s) into `locals`
                // (R2a simple / R2c destructure); a dependent read hits the map.
                StmtKind::Let { binding, value } => {
                    binding::emit_let(fb, module, inputs, locals, (binding, *value, stmt.span))?;
                }
                StmtKind::Expr(e) => emit_effect(fb, module, inputs, locals, *e)?,
                _ => return Err(CodegenError::Unsupported(stmt.span)),
            }
        }
        let tail = tail.ok_or(CodegenError::Unsupported(node.span))?;
        // Recurse so a `match` (R2b) / nested-block tail is dispatched here too.
        return emit_block_value(fb, module, inputs, locals, tail);
    }
    // A value-position `match` (R2b) dispatches here: a binder arm needs `&mut`.
    if let ExprKind::Match { .. } = &node.kind {
        return match_expr::emit_match_value(fb, module, inputs, locals, id);
    }
    record::emit_scalar_value(fb, module, inputs, locals, id)
}

/// The [`FnId`] a `callee` reference denotes as a *user-defined* function, if
/// any: a direct `Resolution::Item(Fn)` names it, and a `Resolution::Op` that
/// the driver's dispatch bound to a fn yields that fn (a bundled `test { }` mock
/// under E2). Returns `None` for a callee that is neither — the caller then only
/// treats it as a user call when the `FnId` is actually one of the emitted user
/// fns (a provider intrinsic dispatch is not, so it falls through to the
/// intrinsic path).
fn user_fn_callee(inputs: &UnitMainBody<'_>, callee: ExprId) -> Option<FnId> {
    match inputs.body.expr(callee).kind {
        ExprKind::Ref(Resolution::Item(ItemRef::Fn(fn_id))) => Some(fn_id),
        ExprKind::Ref(Resolution::Op(op_id)) => inputs.dispatch.lookup(op_id),
        _ => None,
    }
}
