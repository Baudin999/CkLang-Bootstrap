//! The **indirect-call tier** (LC7) — the mechanical emit of
//! [`ExprKind::FuncAddr`] and [`ExprKind::CallIndirect`], split out of the
//! value walk to keep [`super::value`] under the file-LoC cap (R3).
//!
//! Both arms are ~1:1 Floor-core → Cranelift maps, per the `docs/lowering.md` §2
//! discipline: `FuncAddr` is one `func_addr` against the referenced fn's
//! declared `FuncId`; `CallIndirect` imports the [`IndirectSig`]-declared
//! signature (each [`ValueRepr`] expanded through the shared
//! [`super::value::repr_types`] law — nothing re-derived) and issues one
//! `call_indirect`. This is the `FS7a` behavior-dispatch mechanism:
//! `Supervisor.ck`'s call-compiled-behavior consumes exactly this pair, and
//! LC8's closure conversion calls a converted lambda through it.

use cranelift_codegen::ir::{AbiParam, InstBuilder, Signature, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::Module;
use cranelift_object::ObjectModule;

use ck_lower::floor_ir::{ExprId, ExprKind, IndirectSig};

use super::arg::emit_arg;
use super::value::{emit_scalar_value, repr_types};
use super::{CodegenError, LocalSlots, UnitMainBody};

/// Emit an [`ExprKind::FuncAddr`] — one pointer word naming an emitted
/// function, via Cranelift `func_addr`. The referenced fn must be one of the
/// emitted user fns (the driver discovered and emitted it); anything else is
/// an honest error, never a dangling address.
pub(super) fn emit_func_addr(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let node = inputs.body.expr(id);
    let ExprKind::FuncAddr { func } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let func_id = inputs
        .user_fns
        .get(func)
        .ok_or(CodegenError::Unsupported(node.span))?;
    let func_ref = module.declare_func_in_func(*func_id, fb.func);
    Ok(fb.ins().func_addr(inputs.pointer, func_ref))
}

/// Emit an [`ExprKind::CallIndirect`] in **value position**: exactly one
/// result word (a multi-word return — a `String` pair — in value position is
/// an honest error, mirroring the direct-call frame).
pub(super) fn emit_call_indirect_value(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let results = emit_call_indirect(fb, module, inputs, locals, id)?;
    match results.as_slice() {
        [value] => Ok(*value),
        _ => Err(CodegenError::Unsupported(inputs.body.expr(id).span)),
    }
}

/// Emit an [`ExprKind::CallIndirect`] in **effect position**: its result
/// word(s), if any, are discarded.
pub(super) fn emit_call_indirect_effect(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<(), CodegenError> {
    let _ = emit_call_indirect(fb, module, inputs, locals, id)?;
    Ok(())
}

/// The shared `call_indirect` emit: materialize the function-pointer word,
/// flatten the arguments through the shared [`emit_arg`] frame (a `String`
/// argument expands to its `(ptr, len)` pair exactly as at a direct call),
/// import the declared signature, and issue the call. Returns the
/// instruction's result values (empty for a `Unit` signature).
fn emit_call_indirect(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<Vec<Value>, CodegenError> {
    let node = inputs.body.expr(id);
    let ExprKind::CallIndirect { fn_ptr, sig, args } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let callee = emit_scalar_value(fb, module, inputs, locals, *fn_ptr)?;
    let mut arg_vals = Vec::new();
    for &arg in args {
        emit_arg(fb, module, inputs, locals, arg, &mut arg_vals)?;
    }
    Ok(emit_declared_call(
        fb, module, inputs, callee, &arg_vals, sig,
    ))
}

/// **The one `call_indirect` emit.** Import the signature `sig` DECLARES and
/// issue exactly one Cranelift `call_indirect` against it, returning the
/// instruction's results (empty for a `Unit` callee).
///
/// Both producers come through here (owner ruling #32, 2026-08-13):
///
/// - the **`Floor::call_indirect` leaf**, declaring [`IndirectSig::unit`] — its
///   own CkLang signature, no operand past the callee word;
/// - the **[`ExprKind::CallIndirect`] node**, declaring whatever signature the
///   producing pass fixed at that site.
///
/// So the leaf is no longer a second mechanism with a hardcoded shape: it is
/// the same emit at the narrowest declaration. A pass that needs a wider callee
/// declares a wider `IndirectSig` and changes nothing here — which is what
/// makes this "producer-side work only". Still exactly one machine
/// instruction, still zero translation: the 1:1 floor law is untouched, because
/// a signature is a declaration about the call, not an operation added to it.
pub(super) fn emit_declared_call(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    callee: Value,
    args: &[Value],
    sig: &IndirectSig,
) -> Vec<Value> {
    let sig_ref = fb.import_signature(declared_signature(module, inputs, sig));
    let call = fb.ins().call_indirect(sig_ref, callee, args);
    fb.inst_results(call).to_vec()
}

/// Build the Cranelift [`Signature`] an [`IndirectSig`] declares: each param /
/// return [`ck_lower::layout::ValueRepr`] expands to its type list through the
/// one shared [`repr_types`] law — the declaration is the whole contract (a
/// pointer carries no signature at runtime).
fn declared_signature(
    module: &ObjectModule,
    inputs: &UnitMainBody<'_>,
    sig: &IndirectSig,
) -> Signature {
    let mut out = module.make_signature();
    for repr in &sig.params {
        for ty in repr_types(repr, inputs.pointer) {
            out.params.push(AbiParam::new(ty));
        }
    }
    if let Some(ret) = &sig.ret {
        for ty in repr_types(ret, inputs.pointer) {
            out.returns.push(AbiParam::new(ty));
        }
    }
    out
}
