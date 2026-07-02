#![forbid(unsafe_code)]

//! The `Floor IR → Cranelift IR → object` pass — the backend.
//!
//! Since LC2 the Floor IR arrives **block-based and scalar-desugared**: literal
//! values are folded onto `Const` nodes, integer arithmetic / comparisons are
//! primitive `IntOp`s, and every `match` is already a decision tree of blocks +
//! `Branch` / `Jump` terminators (the pass owns those decisions — `ck_lower`).
//! This crate's job is the **mechanical** translation ([`emit_cfg_body`],
//! private): Floor block → Cranelift block, `Branch` → `brif`, `Jump` → `jump`,
//! block param → Cranelift block param, `Const`/`IntOp` → `iconst`/`iadd`/…,
//! `Trap` → `trap`, and `Return` → the entry wrapper's return shape.
//!
//! The **transitional high-level tier** (records / lists / String `+` /
//! mock-state — LC3/LC4/LC5) still has per-feature modules here (`record`,
//! `list`, `concat`, `mock_state`, …); they retire as the pass grows the
//! memory primitives.
//!
//! **Entry shapes.** [`emit_object`] emits the process `main` for a `-> Int`
//! literal/arith body (calls the floor's `ck_rt_exit_code`);
//! [`emit_fn_main_object`] the libc-linked `-> Unit` `fn main`;
//! [`freestanding`] the no-libc `ck_entry`; [`actor`] / [`test_object`] the
//! actor and test binaries. The driver ([`ck_driver`]) links the object against
//! the floor. See `docs/impl/lowering/01-cranelift-emit.md`.

use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

use cranelift_codegen::Context;
use cranelift_codegen::ir::{AbiParam, Block, BlockArg, InstBuilder, TrapCode, Type, Value, types};
use cranelift_codegen::isa::OwnedTargetIsa;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use ck_hir::{FnId, ItemRef, LocalId};
use ck_span::Span;

use ck_lower::floor_ir::{self, BlockData, ExprId, ExprKind, Resolution, StmtKind, Terminator};

mod actor;
mod assert;
mod binding;
mod call;
mod concat;
mod freestanding;
mod list;
mod mock_layout;
mod mock_state;
mod record;
mod resolution;
mod strings;
mod test_object;
mod user_fn;

pub use actor::{ActorBehavior, emit_actor_object};
pub use freestanding::{emit_fn_main_object_freestanding, fn_main_is_freestanding};
pub use mock_layout::{ElemField, ElemLayout, ScalarKind};
pub use mock_state::{MockField, MockStateInput};
pub use resolution::{AssertOps, IntrinsicTargets, MemTypes, OpDispatch, VariantTags};
pub use test_object::{SharedTestArtifacts, TestFn, TestMock, emit_tests_object};
pub use user_fn::UserFn;

use mock_state::MockStateCx;

use concat::emit_arg;

/// A per-body map from a resolved body-local ([`LocalId`]) to the Cranelift
/// value list it currently holds. A `String` local is the `(ptr, len)` pair (two
/// values); an `Int` local one `i64`. Populated by parameter binds, `let`
/// statements, and Floor block-param binds (the pass's synthetic locals — a
/// match scrutinee temp, a merge param); read by the `Ref`-to-local paths.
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

/// The user trap code the impossible exhaustive-match fallthrough carries
/// ([`Terminator::Trap`]). The front-end proved the closed tag set covered
/// (TY7 / E0719), so the block is unreachable; the trap only keeps the CFG
/// well-formed.
const EXHAUSTIVE_FALLTHROUGH: TrapCode = TrapCode::unwrap_user(1);

/// A failure to lower a [`floor_ir::Body`] to a host object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodegenError {
    /// A Floor IR form outside the emitted frame (a transitional node in a
    /// position its module does not handle yet). Carries the offending node's
    /// source span.
    Unsupported(Span),
    /// Cranelift could not build the host ISA or assemble the object module.
    Backend(String),
}

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(span) => write!(f, "unsupported Floor IR form at {span:?}"),
            Self::Backend(msg) => write!(f, "cranelift backend error: {msg}"),
        }
    }
}

impl std::error::Error for CodegenError {}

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

/// Build the host ISA for the backend: no optimization (nothing to optimize
/// yet), position-independent so the default `cc` link works.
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

/// Build the host ISA with the shared settings, `is_pic` chosen by the caller
/// (PIC for the libc-linked paths, non-PIC for the freestanding `-no-pie` path —
/// see [`freestanding`]). `has_sse41` is always enabled — the primary
/// `stdlib.md` §4.6 mitigation so Cranelift inlines float rounding instead of
/// emitting an unbacked libcall.
pub(crate) fn host_isa_with(is_pic: bool) -> Result<OwnedTargetIsa, CodegenError> {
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
    let result = emit_value(&mut fb, body, value)?;
    let exit_ref = module.declare_func_in_func(exit_id, fb.func);
    let call = fb.ins().call(exit_ref, &[result]);
    let code = fb.inst_results(call)[0];
    fb.ins().return_(&[code]);
    fb.finalize();
    Ok(())
}

/// Recursively emit the Cranelift value of one **context-free** Floor IR
/// expression (no locals, no maps): a `Const` scalar, a primitive `IntOp`, a
/// transitional `BinaryOp` (an untyped body's operator), and prefix `-`.
fn emit_value(
    fb: &mut FunctionBuilder,
    body: &floor_ir::Body,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let node = body.expr(id);
    match &node.kind {
        ExprKind::Const(c) => strings::emit_scalar_const(fb, c, node.span),
        ExprKind::IntOp { op, a, b } => {
            let l = emit_value(fb, body, *a)?;
            let r = emit_value(fb, body, *b)?;
            Ok(binding::apply_scalar_op(fb, *op, (l, r)))
        }
        ExprKind::BinaryOp { op, lhs, rhs } => {
            let l = emit_value(fb, body, *lhs)?;
            let r = emit_value(fb, body, *rhs)?;
            binding::apply_int_binop(fb, *op, (l, r), node.span)
        }
        ExprKind::UnaryOp {
            op: floor_ir::UnOp::Neg,
            operand,
        } => {
            let v = emit_value(fb, body, *operand)?;
            Ok(fb.ins().ineg(v))
        }
        _ => Err(CodegenError::Unsupported(node.span)),
    }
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

/// The body-side inputs the emit walk threads: the lowered body, its source
/// text, the intrinsic table, the resolution maps, and the host pointer type
/// (also `usize`'s Cranelift type). Grouped so the builder's parameter list
/// stays readable.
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

/// How a Floor [`Terminator::Return`] materializes in the enclosing entry
/// wrapper. The Floor IR carries the tail expression; the wrapper decides
/// whether it is a **value** (a `-> Int` entry, a value-returning user fn) or
/// an **effect-position** tail (a `-> Unit` body's trailing call) — exactly
/// where that decision lived before LC2.
#[derive(Clone, Copy)]
pub(crate) enum ReturnMode {
    /// The libc `-> Unit` `fn main`: run the tail for effect, then
    /// `return ck_rt_exit_code(0)`.
    UnitExit(FuncId),
    /// The freestanding `-> Unit` `ck_entry`: tail for effect, `return 0:i64`.
    UnitZeroWord,
    /// A value return (`-> Int` freestanding entry, a value-returning user
    /// fn): the tail is required and returns as the single result word.
    ValueWord,
    /// A void return (an actor/test behavior fn, a `Unit` user fn): tail for
    /// effect, `return` with no values.
    UnitVoid,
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

/// The mechanical Floor CFG → Cranelift walk every entry wrapper shares. Called
/// with the builder positioned in the wrapper's (already sealed) entry block,
/// after its preamble (boot call / parameter binds / mock-region init): creates
/// one Cranelift block per Floor block, jumps into the Floor entry, then emits
/// each block in id order — params bound into `locals`, statements, then the
/// terminator (`Jump` → `jump`, `Branch` → `brif`, `Trap` → `trap`, `Return` →
/// the wrapper's [`ReturnMode`]). Block params are appended at the first jump
/// into a block (the pass guarantees every predecessor precedes its target),
/// typed by the argument values. Seals every block at the end (the full CFG is
/// known).
pub(crate) fn emit_cfg_body(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    mode: ReturnMode,
) -> Result<(), CodegenError> {
    let body = inputs.body;
    let blocks: Vec<Block> = body.blocks().iter().map(|_| fb.create_block()).collect();
    fb.ins().jump(blocks[0], &[]);
    for (data, block) in body.blocks().iter().zip(&blocks) {
        fb.switch_to_block(*block);
        bind_block_params(fb, *block, data, locals)?;
        for stmt in &data.stmts {
            match &stmt.kind {
                StmtKind::Let { binding, value } => {
                    binding::emit_let(fb, module, inputs, locals, (binding, *value, stmt.span))?;
                }
                StmtKind::Expr(e) => emit_effect(fb, module, inputs, locals, *e)?,
                StmtKind::Unsupported => return Err(CodegenError::Unsupported(stmt.span)),
            }
        }
        emit_terminator(fb, module, inputs, locals, (data, &blocks), mode)?;
    }
    fb.seal_all_blocks();
    Ok(())
}

/// Bind a Floor block's params (synthetic locals) to the Cranelift block's
/// param values, so a `Ref` to a merge param reads like any local. The params
/// were appended by the first jump into the block; a count mismatch means the
/// pass emitted a param-carrying block with no preceding jump — a lowering
/// invariant break, not a user error.
fn bind_block_params(
    fb: &FunctionBuilder,
    block: Block,
    data: &BlockData,
    locals: &mut LocalSlots,
) -> Result<(), CodegenError> {
    if data.params.is_empty() {
        return Ok(());
    }
    let values: Vec<Value> = fb.block_params(block).to_vec();
    if values.len() != data.params.len() {
        return Err(CodegenError::Backend(format!(
            "floor block declares {} params but {} were materialized by its predecessors",
            data.params.len(),
            values.len()
        )));
    }
    for (local, value) in data.params.iter().zip(values) {
        locals.insert(*local, vec![value]);
    }
    Ok(())
}

/// Emit one Floor block's terminator — the mechanical 1:1 map onto Cranelift
/// terminators. `parts` is `(the block's data, the Floor→Cranelift block map)`.
fn emit_terminator(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    parts: (&BlockData, &[Block]),
    mode: ReturnMode,
) -> Result<(), CodegenError> {
    let (data, blocks) = parts;
    match &data.terminator {
        Terminator::Jump { block, args } => {
            let target = blocks[block.0 as usize];
            let mut vals = Vec::with_capacity(args.len());
            for &arg in args {
                vals.push(record::emit_scalar_value(fb, module, inputs, locals, arg)?);
            }
            // First jump into a param-carrying block materializes its params,
            // typed by the argument values (the pass's block order guarantees
            // every jump precedes the switch to its target).
            if fb.block_params(target).is_empty() {
                for v in &vals {
                    fb.append_block_param(target, fb.func.dfg.value_type(*v));
                }
            }
            let block_args: Vec<BlockArg> = vals.into_iter().map(BlockArg::Value).collect();
            fb.ins().jump(target, &block_args);
        }
        Terminator::Branch {
            cond,
            then_block,
            else_block,
        } => {
            let c = record::emit_scalar_value(fb, module, inputs, locals, *cond)?;
            fb.ins().brif(
                c,
                blocks[then_block.0 as usize],
                &[],
                blocks[else_block.0 as usize],
                &[],
            );
        }
        Terminator::Trap => {
            fb.ins().trap(EXHAUSTIVE_FALLTHROUGH);
        }
        Terminator::Return(operand) => {
            emit_return(fb, module, inputs, locals, (*operand, data.span), mode)?;
        }
    }
    Ok(())
}

/// Emit one Floor `Return` in the enclosing wrapper's [`ReturnMode`] (see the
/// enum for the shapes). `parts` is `(the tail expression, the block span)`.
fn emit_return(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    parts: (Option<ExprId>, Span),
    mode: ReturnMode,
) -> Result<(), CodegenError> {
    let (operand, span) = parts;
    // The Unit-shaped modes run the tail (if any) for effect; the value mode
    // requires it as the returned word.
    match mode {
        ReturnMode::UnitExit(exit_id) => {
            if let Some(e) = operand {
                emit_effect(fb, module, inputs, locals, e)?;
            }
            let zero = fb.ins().iconst(types::I64, 0);
            let exit_ref = module.declare_func_in_func(exit_id, fb.func);
            let call = fb.ins().call(exit_ref, &[zero]);
            let code = fb.inst_results(call)[0];
            fb.ins().return_(&[code]);
        }
        ReturnMode::UnitZeroWord => {
            if let Some(e) = operand {
                emit_effect(fb, module, inputs, locals, e)?;
            }
            let zero = fb.ins().iconst(types::I64, 0);
            fb.ins().return_(&[zero]);
        }
        ReturnMode::ValueWord => {
            let e = operand.ok_or(CodegenError::Unsupported(span))?;
            let value = record::emit_scalar_value(fb, module, inputs, locals, e)?;
            fb.ins().return_(&[value]);
        }
        ReturnMode::UnitVoid => {
            if let Some(e) = operand {
                emit_effect(fb, module, inputs, locals, e)?;
            }
            fb.ins().return_(&[]);
        }
    }
    Ok(())
}

/// Emit one Floor IR expression for its **effect** (its value, if any, is
/// discarded). The frame: an intrinsic / user-fn / assert `Call`, or a
/// mock-state list mutation. Any other form is outside the effect frame.
pub(crate) fn emit_effect(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    id: ExprId,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(id);
    match &node.kind {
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
