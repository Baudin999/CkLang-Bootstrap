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

use std::fmt;

use cranelift_codegen::Context;
use cranelift_codegen::ir::{AbiParam, InstBuilder, Type, Value, types};
use cranelift_codegen::isa::OwnedTargetIsa;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use ck_span::Span;

use crate::floor_ir::{self, BinOp, ExprId, ExprKind, Lit, UnOp};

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

/// A failure to lower a [`floor_ir::Body`] to a host object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodegenError {
    /// A Floor IR form outside the F2 frame (only `Int` literals and `+`/`-`/`*`
    /// over them lower today). Carries the offending node's source span.
    Unsupported(Span),
    /// An `Int` literal whose source text could not be read as a base-10 integer
    /// — the span did not index into `src`, or the slice was not an integer.
    IntLiteral(Span),
    /// Cranelift could not build the host ISA or assemble the object module.
    Backend(String),
}

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(span) => write!(f, "unsupported Floor IR form at {span:?}"),
            Self::IntLiteral(span) => write!(f, "unreadable Int literal at {span:?}"),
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

/// Emit a host object whose `main` boots the floor and runs the actor `name` —
/// the order-5a actor-entry path (`substrate-and-supervisor.md`). No user body
/// is lowered: the synthesized `main` embeds `name` as a read-only data symbol
/// and tail-calls the floor's `ck_rt_run_actor` with `(name_ptr, name_len)`,
/// returning that call's `i32` exit status. The actor's `spawn` behavior is not
/// evaluated yet — behavior evaluation is a later slice. The literal/arith
/// `fn main` path stays in [`emit_object`], untouched.
///
/// # Errors
/// [`CodegenError::Backend`] if Cranelift fails to build the host ISA, declare
/// the import or the data symbol, or assemble the object module.
pub fn emit_actor_object(name: &str) -> Result<Vec<u8>, CodegenError> {
    let isa = host_isa()?;
    let pointer = isa.pointer_type();
    let object_builder = ObjectBuilder::new(isa, "ck_program", default_libcall_names())
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut module = ObjectModule::new(object_builder);

    // `i32 ck_rt_run_actor(const u8 *name, usize name_len)` — both pointer-width.
    let mut run_sig = module.make_signature();
    run_sig.params.push(AbiParam::new(pointer));
    run_sig.params.push(AbiParam::new(pointer));
    run_sig.returns.push(AbiParam::new(types::I32));
    let run_id = module
        .declare_function(RUN_ACTOR_SYMBOL, Linkage::Import, &run_sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

    // The actor name as a private read-only data symbol the entry reads via
    // `(ptr, len)`; not exported, so it never clashes across binaries.
    let name_id = module
        .declare_data("ck_actor_name", Linkage::Local, false, false)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut name_data = DataDescription::new();
    name_data.define(name.as_bytes().to_vec().into_boxed_slice());
    module
        .define_data(name_id, &name_data)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;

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

/// Build the body of an actor binary's `main`: materialize the embedded name
/// symbol's address, pass `(name_ptr, name_len)` to the imported
/// `ck_rt_run_actor`, and return its `i32` result. `parts` is
/// `(run_id, name_id, name_len)` — the import, the name data symbol, and the
/// name's byte length; `pointer` is the host pointer type (also `usize`'s type).
fn build_actor_main(
    module: &mut ObjectModule,
    ctx: &mut Context,
    fb_ctx: &mut FunctionBuilderContext,
    parts: (FuncId, DataId, usize),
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

    let run_ref = module.declare_func_in_func(run_id, fb.func);
    let call = fb.ins().call(run_ref, &[name_ptr, name_len_val]);
    let code = fb.inst_results(call)[0];
    fb.ins().return_(&[code]);
    fb.finalize();
}

/// Build the host ISA for the F2 backend: no optimization (the F1 frame has
/// nothing to optimize), position-independent so the default `cc` link works.
fn host_isa() -> Result<OwnedTargetIsa, CodegenError> {
    let mut flags = settings::builder();
    flags
        .set("opt_level", "none")
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    flags
        .set("is_pic", "true")
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let isa_builder =
        cranelift_native::builder().map_err(|e| CodegenError::Backend(e.to_owned()))?;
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
            match op {
                BinOp::Add => Ok(fb.ins().iadd(l, r)),
                BinOp::Sub => Ok(fb.ins().isub(l, r)),
                BinOp::Mul => Ok(fb.ins().imul(l, r)),
                _ => Err(CodegenError::Unsupported(node.span)),
            }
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
