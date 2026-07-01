//! `Assert::*` lowering (slice P2.1) — the codegen half of the assert
//! observation.
//!
//! `Assert` is **ambient** (`decisions-assert-model.md`): its ops carry no
//! effect row and no provider DI, so codegen special-cases the two soft ops by
//! their built-in [`OpId`]s (threaded down as [`super::AssertOps`]) rather than
//! routing them through provider dispatch. Both lower to the floor's single soft
//! primitive `ck_rt_assert_check`, which emits an `AssertEvaluated` observation
//! and continues — a failed assert is **non-fatal**.
//!
//! - `Assert::check(pred, hint)` — evaluate `pred` to an `i8` `Bool`, pass the
//!   predicate's *source text* and the hint, and call the primitive.
//! - `Assert::equal(a, b, hint)` — desugar to `check(a == b, hint)`: emit
//!   `icmp eq` over the two operands and synthesize the predicate text
//!   `"<a> == <b>"`. The floor primitive is `check`; `equal` is pure sugar.
//!
//! `Assert::guard` (the fatal sibling) and non-`Int` operands are later slices.

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{AbiParam, InstBuilder, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{Linkage, Module};
use cranelift_object::ObjectModule;

use ck_span::Span;

use crate::floor_ir::{ExprId, ExprKind, Resolution};

use super::record::emit_scalar_value;
use super::strings::{emit_bytes, emit_string};
use super::{CodegenError, LocalSlots, UnitMainBody};

/// If `callee` names an ambient `Assert::*` soft-op, lower the call and return
/// `Some(result)`; otherwise `None`, so the caller falls through to its ordinary
/// call handling. Keeps the assert special-casing (and its branching) out of the
/// codegen root's `emit_effect`.
pub(super) fn try_emit(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    callee: ExprId,
    args: &[ExprId],
    site: Span,
) -> Option<Result<(), CodegenError>> {
    let ExprKind::Ref(Resolution::Op(op_id)) = inputs.body.expr(callee).kind else {
        return None;
    };
    if Some(op_id) == inputs.asserts.check {
        return Some(emit_check(fb, module, inputs, locals, args, site));
    }
    if Some(op_id) == inputs.asserts.equal {
        return Some(emit_equal(fb, module, inputs, locals, args, site));
    }
    None
}

/// The floor's soft-assert leaf (`ck_rt::assert::ck_rt_assert_check`), imported
/// and resolved against `libck_rt.a` at link time. Its C-ABI is
/// `void ck_rt_assert_check(u8 passed, const u8 *pred, usize pred_len,
/// const u8 *hint, usize hint_len, u32 file, u32 start, u32 end)`.
const ASSERT_CHECK_SYMBOL: &str = "ck_rt_assert_check";

/// Lower `Assert::check(pred, hint)` at call site `site`: evaluate `pred` to an
/// `i8` `Bool`, materialize the predicate's source text and the hint literal,
/// and call the floor soft-assert leaf. Continues regardless of the outcome
/// (non-fatal).
pub(super) fn emit_check(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    args: &[ExprId],
    site: Span,
) -> Result<(), CodegenError> {
    let [pred, hint] = args else {
        return Err(CodegenError::Unsupported(site));
    };
    let passed = emit_scalar_value(fb, module, inputs, locals, *pred)?;
    let predicate = source_text(inputs, *pred)?;
    let (pred_ptr, pred_len) = emit_bytes(fb, module, predicate.as_bytes(), inputs.pointer)?;
    let (hint_ptr, hint_len) = emit_string(
        fb,
        module,
        inputs.src,
        hint_span(inputs, *hint)?,
        inputs.pointer,
    )?;
    emit_call(
        fb,
        module,
        inputs,
        (passed, pred_ptr, pred_len, hint_ptr, hint_len),
        site,
    )
}

/// Lower `Assert::equal(a, b, hint)` at call site `site` by desugaring to
/// `check(a == b, hint)`: emit `icmp eq` over the two operands, synthesize the
/// predicate text `"<a> == <b>"` from their source, and call the same floor
/// soft-assert leaf. `Int` operands only this slice.
pub(super) fn emit_equal(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    args: &[ExprId],
    site: Span,
) -> Result<(), CodegenError> {
    let [lhs, rhs, hint] = args else {
        return Err(CodegenError::Unsupported(site));
    };
    let l = emit_scalar_value(fb, module, inputs, locals, *lhs)?;
    let r = emit_scalar_value(fb, module, inputs, locals, *rhs)?;
    let passed = fb.ins().icmp(IntCC::Equal, l, r);
    let predicate = format!(
        "{} == {}",
        source_text(inputs, *lhs)?,
        source_text(inputs, *rhs)?
    );
    let (pred_ptr, pred_len) = emit_bytes(fb, module, predicate.as_bytes(), inputs.pointer)?;
    let (hint_ptr, hint_len) = emit_string(
        fb,
        module,
        inputs.src,
        hint_span(inputs, *hint)?,
        inputs.pointer,
    )?;
    emit_call(
        fb,
        module,
        inputs,
        (passed, pred_ptr, pred_len, hint_ptr, hint_len),
        site,
    )
}

/// Import and call the floor soft-assert leaf with the evaluated boolean, the
/// predicate/hint `(ptr, len)` pairs, and the call site's span (three `u32`s).
/// `parts` is `(passed, pred_ptr, pred_len, hint_ptr, hint_len)`.
fn emit_call(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    parts: (Value, Value, Value, Value, Value),
    site: Span,
) -> Result<(), CodegenError> {
    let (passed, pred_ptr, pred_len, hint_ptr, hint_len) = parts;
    let file = fb.ins().iconst(types::I32, i64::from(site.file.0));
    let start = fb.ins().iconst(types::I32, i64::from(site.start.0));
    let end = fb.ins().iconst(types::I32, i64::from(site.end.0));

    let mut sig = module.make_signature();
    sig.params.push(AbiParam::new(types::I8));
    sig.params.push(AbiParam::new(inputs.pointer));
    sig.params.push(AbiParam::new(inputs.pointer));
    sig.params.push(AbiParam::new(inputs.pointer));
    sig.params.push(AbiParam::new(inputs.pointer));
    sig.params.push(AbiParam::new(types::I32));
    sig.params.push(AbiParam::new(types::I32));
    sig.params.push(AbiParam::new(types::I32));
    let func_id = module
        .declare_function(ASSERT_CHECK_SYMBOL, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    fb.ins().call(
        func_ref,
        &[
            passed, pred_ptr, pred_len, hint_ptr, hint_len, file, start, end,
        ],
    );
    Ok(())
}

/// The source text of one Floor IR node, recovered from its span — the assert's
/// human-readable predicate text (what the AI reads side-by-side with the site).
fn source_text(inputs: &UnitMainBody<'_>, id: ExprId) -> Result<String, CodegenError> {
    let span = inputs.body.expr(id).span;
    inputs
        .src
        .get(span.start.0 as usize..span.end.0 as usize)
        .map(|t| t.trim().to_owned())
        .ok_or(CodegenError::Unsupported(span))
}

/// The span of the assert's `hint` argument — required to be a `String` literal
/// this slice (the message text). Any other form is outside the frame.
fn hint_span(inputs: &UnitMainBody<'_>, id: ExprId) -> Result<Span, CodegenError> {
    let node = inputs.body.expr(id);
    match node.kind {
        crate::floor_ir::ExprKind::Lit(crate::floor_ir::Lit::Str) => Ok(node.span),
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}
