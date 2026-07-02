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
//! - `Assert::equal(a, b, hint)` — desugar to `check(a == b, hint)`, dispatching
//!   the `==` by the operands' **value form** (manifest typing): a **scalar**
//!   operand (`Int` / bare variant tag — one `i64`) uses `icmp eq`; a **`String`**
//!   operand (the `(ptr, len)` pair — two words) uses a byte comparison (length
//!   check + libc `memcmp`, P2.5). The predicate text `"<a> == <b>"` is synthesized
//!   from source either way. The floor primitive is `check`; `equal` is pure sugar.
//!
//! `Assert::guard` (the fatal sibling) is a later slice.

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{AbiParam, BlockArg, InstBuilder, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{Linkage, Module};
use cranelift_object::ObjectModule;

use ck_span::Span;

use ck_lower::floor_ir::{BinOp, ConstVal, ExprId, ExprKind, Resolution};

use super::leaf::emit_memcmp;
use super::strings::emit_bytes;
use super::value::{emit_arg, emit_scalar_value};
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
    let passed = emit_predicate(fb, module, inputs, locals, *pred, site)?;
    let predicate = source_text(inputs, *pred)?;
    let (pred_ptr, pred_len) = emit_bytes(fb, module, predicate.as_bytes(), inputs.pointer)?;
    let hint_text = hint_text(inputs, *hint)?;
    let (hint_ptr, hint_len) = emit_bytes(fb, module, hint_text.as_bytes(), inputs.pointer)?;
    emit_call(
        fb,
        module,
        inputs,
        (passed, pred_ptr, pred_len, hint_ptr, hint_len),
        site,
    )
}

/// Evaluate an `Assert::check` predicate to its `i8` `Bool`. A top-level `==`
/// predicate routes through the operand-value-form dispatch [`emit_eq`] (so a
/// `String` / record-field / list-element / mock-state operand is a valid
/// predicate, not just a scalar) — the same machinery `Assert::equal` desugars
/// to; any other predicate is a scalar `Bool` ([`emit_scalar_value`]).
fn emit_predicate(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    pred: ExprId,
    site: Span,
) -> Result<Value, CodegenError> {
    if let ExprKind::BinaryOp {
        op: BinOp::Eq,
        lhs,
        rhs,
    } = inputs.body.expr(pred).kind
    {
        return emit_eq(fb, module, inputs, locals, (lhs, rhs), site);
    }
    emit_scalar_value(fb, module, inputs, locals, pred)
}

/// Lower `Assert::equal(a, b, hint)` at call site `site` by desugaring to
/// `check(a == b, hint)`: evaluate the `==` to an `i8` `Bool` ([`emit_eq`],
/// dispatched by operand value form), synthesize the predicate text `"<a> == <b>"`
/// from their source, and call the same floor soft-assert leaf.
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
    let passed = emit_eq(fb, module, inputs, locals, (*lhs, *rhs), site)?;
    let predicate = format!(
        "{} == {}",
        source_text(inputs, *lhs)?,
        source_text(inputs, *rhs)?
    );
    let (pred_ptr, pred_len) = emit_bytes(fb, module, predicate.as_bytes(), inputs.pointer)?;
    let hint_text = hint_text(inputs, *hint)?;
    let (hint_ptr, hint_len) = emit_bytes(fb, module, hint_text.as_bytes(), inputs.pointer)?;
    emit_call(
        fb,
        module,
        inputs,
        (passed, pred_ptr, pred_len, hint_ptr, hint_len),
        site,
    )
}

/// Lower `a == b` to an `i8` `Bool`, dispatched by the operands' **value form**
/// (manifest typing — the run path is resolve-only, so the operand's kind is read
/// from the Cranelift word list [`emit_arg`] materializes, not from a type). Each
/// operand flows through the shared `emit_arg` value frame, so every source is a
/// valid operand: a literal, a `String`/`Int` local (parameter), a `+`
/// concatenation, a projected record field, or an indexed list element.
///
/// - **scalar `==` scalar** (`[l]` vs `[r]` — `Int` / bare-variant tag, one
///   `i64`): `icmp eq` (P2.1/P2.3), yielding the `i8` condition.
/// - **`String` `==` `String`** (`[lptr, llen]` vs `[rptr, rlen]` — the pair):
///   a byte comparison ([`emit_string_eq`], P2.5) — value equality is a real byte
///   compare (`[[project_type_vs_value_operators]]`).
/// - a mismatched shape (scalar vs `String`, or an unsupported operand) is a
///   defensive [`CodegenError::Unsupported`] (a type error the front-end catches).
fn emit_eq(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    operands: (ExprId, ExprId),
    site: Span,
) -> Result<Value, CodegenError> {
    let (lhs, rhs) = operands;
    let mut lvals = Vec::new();
    emit_arg(fb, module, inputs, locals, lhs, &mut lvals)?;
    let mut rvals = Vec::new();
    emit_arg(fb, module, inputs, locals, rhs, &mut rvals)?;
    if let ([l], [r]) = (lvals.as_slice(), rvals.as_slice()) {
        return Ok(fb.ins().icmp(IntCC::Equal, *l, *r));
    }
    if let ([lptr, llen], [rptr, rlen]) = (lvals.as_slice(), rvals.as_slice()) {
        return emit_string_eq(fb, module, inputs, (*lptr, *llen), (*rptr, *rlen));
    }
    Err(CodegenError::Unsupported(site))
}

/// Byte-compare two `String` values to an `i8` `Bool` — value `==` is a real byte
/// comparison (`[[project_type_vs_value_operators]]`). **First compare lengths**:
/// unequal lengths short-circuit to `false` without touching the bytes; equal
/// lengths decide on `memcmp(lptr, rptr, len) == 0`. A zero length makes `memcmp`
/// a no-op that returns equal without reading either pointer (C `memcmp(_, _, 0)`),
/// so empty strings compare equal for free. `lhs`/`rhs` are `(ptr, len)` pairs.
fn emit_string_eq(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    lhs: (Value, Value),
    rhs: (Value, Value),
) -> Result<Value, CodegenError> {
    let (lptr, llen) = lhs;
    let (rptr, rlen) = rhs;
    let eq_len = fb.ins().icmp(IntCC::Equal, llen, rlen);

    let cmp_block = fb.create_block();
    let merge_block = fb.create_block();
    fb.append_block_param(merge_block, types::I8);

    // Lengths differ → unequal, skip `memcmp` (guards against reading past the
    // shorter block); lengths equal → compare the `llen` bytes.
    let unequal = fb.ins().iconst(types::I8, 0);
    fb.ins().brif(
        eq_len,
        cmp_block,
        &[],
        merge_block,
        &[BlockArg::Value(unequal)],
    );

    fb.switch_to_block(cmp_block);
    fb.seal_block(cmp_block);
    // The compare leaf: the freestanding path (armed alloc target, FS-test)
    // lays a CFG byte loop; the libc path keeps `memcmp` bit-identically.
    let bytes_eq = if inputs.alloc_target.is_some() {
        super::leaf::emit_bytes_eq(fb, inputs.pointer, (lptr, rptr, llen))
    } else {
        let cmp = emit_memcmp(fb, module, inputs.pointer, (lptr, rptr, llen))?;
        let zero = fb.ins().iconst(types::I32, 0);
        fb.ins().icmp(IntCC::Equal, cmp, zero)
    };
    fb.ins().jump(merge_block, &[BlockArg::Value(bytes_eq)]);

    fb.switch_to_block(merge_block);
    fb.seal_block(merge_block);
    Ok(fb.block_params(merge_block)[0])
}

/// Call the soft-assert observation sink with the evaluated boolean, the
/// predicate/hint `(ptr, len)` pairs, and the call site's span. `parts` is
/// `(passed, pred_ptr, pred_len, hint_ptr, hint_len)`.
///
/// Two sinks, chosen by [`super::AssertOps::target`] (FS-test): the **armed**
/// freestanding test path calls the emitted CkLang `Assert::soft_check` user
/// fn (`(passed, text, hint, site_file, site_start, site_end)` — the boolean
/// widened to a word, the span words as `Int`s); every libc path keeps the
/// imported `ck_rt_assert_check` floor leaf bit-identically until FS8.
fn emit_call(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    parts: (Value, Value, Value, Value, Value),
    site: Span,
) -> Result<(), CodegenError> {
    let (passed, pred_ptr, pred_len, hint_ptr, hint_len) = parts;
    if let Some(target) = inputs.asserts.target {
        let func_id = *inputs.user_fns.get(&target).ok_or_else(|| {
            CodegenError::Backend(
                "armed assert floor fn was not among the emitted user fns".to_owned(),
            )
        })?;
        let passed_word = fb.ins().uextend(types::I64, passed);
        let file = fb.ins().iconst(types::I64, i64::from(site.file.0));
        let start = fb.ins().iconst(types::I64, i64::from(site.start.0));
        let end = fb.ins().iconst(types::I64, i64::from(site.end.0));
        let func_ref = module.declare_func_in_func(func_id, fb.func);
        fb.ins().call(
            func_ref,
            &[
                passed_word,
                pred_ptr,
                pred_len,
                hint_ptr,
                hint_len,
                file,
                start,
                end,
            ],
        );
        return Ok(());
    }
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

/// The assert's `hint` argument text — required to be a `String` literal (a
/// folded [`ConstVal::Str`] since LC2) this slice. Any other form is outside
/// the frame.
fn hint_text<'a>(inputs: &'a UnitMainBody<'_>, id: ExprId) -> Result<&'a str, CodegenError> {
    let node = inputs.body.expr(id);
    match &node.kind {
        ExprKind::Const(ConstVal::Str(s)) => Ok(s),
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}
