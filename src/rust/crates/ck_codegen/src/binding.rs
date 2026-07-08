//! Run-path `let` bindings + shared integer-operator application (slice R2a).
//!
//! A `let x = <expr>;` in a run-path body binds its initializer's Cranelift
//! word(s) into the body's [`LocalSlots`] map, so later statements and the block
//! tail read `x` back exactly like a parameter — the read path
//! ([`value::emit_scalar_value`] / [`emit_arg`]'s `Ref`-to-local arms) is
//! unchanged. This module owns the *write* half ([`emit_let`]) and the width
//! classifier ([`let_binds_string`]) that decides a scalar (one word) from a
//! `String` (`(ptr, len)`, two words) initializer. The R2c record destructure
//! no longer lands here: since LC3 the pass desugars it into per-field
//! `Load`-initialized simple binds.
//!
//! It also owns [`apply_int_binop`], the integer-operator application shared by
//! the context-free [`value::emit_value`] and the locals-aware
//! [`value::emit_scalar_value`] — factored here so arithmetic reads identically
//! whether or not an operand is a `let`-bound local.

use std::cmp::Ordering;

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{InstBuilder, Type, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_span::Span;

use ck_lower::floor_ir::{
    BinOp, ConstVal, ExprId, ExprKind, FloatBinOp, IntBinOp, LetBinding, Resolution,
};
use ck_lower::layout::{FloatWidth, ValueRepr};

use super::value::emit_arg;
use super::{CodegenError, LocalSlots, UnitMainBody, value};

/// The word count of a bound `String` local — its `(ptr, len)` pair.
const STRING_WORDS: usize = 2;

/// Bind one `let <pattern> = <value>;` into the local slot map. `parts` is
/// `(binding, value, stmt_span)`:
///
/// - [`LetBinding::Simple`]`(Some)` — the R2a path: emit the initializer's
///   Cranelift word(s) ([`bind_value_words`]) and insert them under the local. A
///   bound local reads back exactly like a parameter (`emit_scalar_value` /
///   `emit_arg` handle either width), so the read path needs no new code.
/// - [`LetBinding::StrPair`] — the LC4 concat desugaring's component split:
///   the initializer's two `String` words bind into the `ptr` / `len` locals.
/// - [`LetBinding::RestList`] — the pure `[..rest]` whole-list bind over a
///   **non-literal** initializer (the pass Simple-binds the literal case,
///   LC4): a real [`CodegenError::Unsupported`] — a list-valued local/param is
///   deferred with the full list-value slice, exactly the pre-LC4 behavior.
/// - [`LetBinding::Simple`]`(None)` — a `_` wildcard or a not-yet-lowered pattern:
///   a real [`CodegenError::Unsupported`], never a silent drop or mis-bind.
pub(super) fn emit_let(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    parts: (&LetBinding, ExprId, Span),
) -> Result<(), CodegenError> {
    let (binding, value, span) = parts;
    match binding {
        LetBinding::Simple(Some(local)) => {
            let words = bind_value_words(fb, module, inputs, locals, value)?;
            locals.insert(*local, words);
            Ok(())
        }
        LetBinding::Simple(None) => Err(CodegenError::Unsupported(span)),
        LetBinding::StrPair { ptr, len } => {
            let mut words = Vec::new();
            emit_arg(fb, module, inputs, locals, value, &mut words)?;
            let [p, l] = words.as_slice() else {
                return Err(CodegenError::Unsupported(span));
            };
            locals.insert(*ptr, vec![*p]);
            locals.insert(*len, vec![*l]);
            Ok(())
        }
        LetBinding::RestList(_) => Err(CodegenError::Unsupported(inputs.body.expr(value).span)),
    }
}

/// The Cranelift word(s) a `let` initializer binds: the `(ptr, len)` pair for a
/// `String`-shaped value via [`emit_arg`], one word for every scalar (`Int`
/// literal, integer arithmetic, a frame base pointer, a one-word `Load`, a
/// scalar call) via [`value::emit_scalar_value`].
fn bind_value_words(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    value: ExprId,
) -> Result<Vec<Value>, CodegenError> {
    if let_binds_string(inputs, locals, value) {
        let mut words = Vec::new();
        emit_arg(fb, module, inputs, locals, value, &mut words)?;
        return Ok(words);
    }
    Ok(vec![value::emit_scalar_value(
        fb, module, inputs, locals, value,
    )?])
}

/// Whether a `let` initializer binds a multi-word `String` value (its
/// `(ptr, len)` pair) rather than a single scalar word. A `String` literal, a
/// reference to a two-word `String` local, a `Load` whose pass-computed repr is
/// the `String` pair (a destructured `String` field, LC3), or a desugared
/// concat result ([`ExprKind::StrValue`], LC4) is multi-word; every other form
/// (an `Int` literal, integer arithmetic, an `Int`/variant local, a frame /
/// arena base pointer, a scalar call) is one word. The transitional untyped
/// `+` (the mock sliver) is *not* classified String here anymore: with
/// `concat.rs` gone there is no shape-guessed concat — an untyped
/// String-shaped `+` is an honest error downstream.
fn let_binds_string(inputs: &UnitMainBody<'_>, locals: &LocalSlots, id: ExprId) -> bool {
    match &inputs.body.expr(id).kind {
        ExprKind::Const(ConstVal::Str(_)) | ExprKind::StrValue { .. } => true,
        ExprKind::Ref(Resolution::Local(local)) => {
            locals.get(local).map(Vec::len) == Some(STRING_WORDS)
        }
        ExprKind::Load { repr, .. } => matches!(repr, ValueRepr::Str),
        _ => false,
    }
}

/// Apply one integer binary operator to its already-emitted operand values:
/// `+`/`-`/`*` lower to `iadd`/`isub`/`imul`; the comparisons `==`/`!=`/`<`/`>`/
/// `<=`/`>=` lower to a signed integer `icmp` (`eq`/`ne`/`slt`/`sgt`/`sle`/`sge`),
/// each an `i8` `Bool` 0/1 — the condition an `Assert::check` / a desugared
/// `Assert::equal` reads, and the scalar scrutinee a `match a > b { … }` branches
/// on (R2b). String / record / variant equality (beyond the scalar `icmp`) are
/// later slices, so any other operator is [`CodegenError::Unsupported`]. Shared by
/// the context-free [`super::emit_value`] and the locals-aware
/// [`value::emit_scalar_value`] so arithmetic + comparison read the same whether
/// or not an operand is a bound local (R2a/R2b). `operands` is `(lhs, rhs)`.
pub(super) fn apply_int_binop(
    fb: &mut FunctionBuilder,
    op: BinOp,
    operands: (Value, Value),
    span: Span,
) -> Result<Value, CodegenError> {
    let (l, r) = operands;
    match op {
        BinOp::Add => Ok(fb.ins().iadd(l, r)),
        BinOp::Sub => Ok(fb.ins().isub(l, r)),
        BinOp::Mul => Ok(fb.ins().imul(l, r)),
        BinOp::Eq => Ok(fb.ins().icmp(IntCC::Equal, l, r)),
        BinOp::Ne => Ok(fb.ins().icmp(IntCC::NotEqual, l, r)),
        BinOp::Lt => Ok(fb.ins().icmp(IntCC::SignedLessThan, l, r)),
        BinOp::Gt => Ok(fb.ins().icmp(IntCC::SignedGreaterThan, l, r)),
        BinOp::Le => Ok(fb.ins().icmp(IntCC::SignedLessThanOrEqual, l, r)),
        BinOp::Ge => Ok(fb.ins().icmp(IntCC::SignedGreaterThanOrEqual, l, r)),
        _ => Err(CodegenError::Unsupported(span)),
    }
}

/// Apply one **primitive** integer operator ([`IntBinOp`], LC2) to its
/// already-emitted operand values — the mechanical 1:1 map onto Cranelift ops.
/// Total: the pass only folds an operator to `IntOp` when this map covers it,
/// so there is no error path (unlike the transitional [`apply_int_binop`]).
pub(super) fn apply_scalar_op(
    fb: &mut FunctionBuilder,
    op: IntBinOp,
    operands: (Value, Value),
) -> Value {
    let (l, r) = operands;
    match op {
        IntBinOp::Add => fb.ins().iadd(l, r),
        IntBinOp::Sub => fb.ins().isub(l, r),
        IntBinOp::Mul => fb.ins().imul(l, r),
        IntBinOp::Eq => fb.ins().icmp(IntCC::Equal, l, r),
        IntBinOp::Ne => fb.ins().icmp(IntCC::NotEqual, l, r),
        IntBinOp::Lt => fb.ins().icmp(IntCC::SignedLessThan, l, r),
        IntBinOp::Gt => fb.ins().icmp(IntCC::SignedGreaterThan, l, r),
        IntBinOp::Le => fb.ins().icmp(IntCC::SignedLessThanOrEqual, l, r),
        IntBinOp::Ge => fb.ins().icmp(IntCC::SignedGreaterThanOrEqual, l, r),
    }
}

/// Apply one **primitive** float operator ([`FloatBinOp`], A3) to its
/// already-emitted operand words — the mechanical 1:1 map onto a native
/// Cranelift op: `+ - * /` → `fadd`/`fsub`/`fmul`/`fdiv`, the comparisons →
/// an **ordered** `fcmp` yielding an `i8` `Bool` (the branch/`match` condition
/// the integer `icmp` also produces). This is the **primitive-op tier** — a
/// single instruction each, never a floor leaf, so the ISA row-set is
/// unchanged. Total (the pass only folds to `FloatOp` when this map covers the
/// operator), so no error path — the float twin of [`apply_scalar_op`].
/// `operands` is `(lhs, rhs)`.
pub(super) fn apply_float_op(
    fb: &mut FunctionBuilder,
    op: FloatBinOp,
    operands: (Value, Value),
) -> Value {
    let (l, r) = operands;
    match op {
        FloatBinOp::Add => fb.ins().fadd(l, r),
        FloatBinOp::Sub => fb.ins().fsub(l, r),
        FloatBinOp::Mul => fb.ins().fmul(l, r),
        FloatBinOp::Div => fb.ins().fdiv(l, r),
        FloatBinOp::Eq => fb.ins().fcmp(FloatCC::Equal, l, r),
        FloatBinOp::Ne => fb.ins().fcmp(FloatCC::NotEqual, l, r),
        FloatBinOp::Lt => fb.ins().fcmp(FloatCC::LessThan, l, r),
        FloatBinOp::Gt => fb.ins().fcmp(FloatCC::GreaterThan, l, r),
        FloatBinOp::Le => fb.ins().fcmp(FloatCC::LessThanOrEqual, l, r),
        FloatBinOp::Ge => fb.ins().fcmp(FloatCC::GreaterThanOrEqual, l, r),
    }
}

/// Apply a **primitive** float width conversion ([`ExprKind::FloatConvert`], A4)
/// to an already-emitted source word: a single native Cranelift `fpromote`
/// (narrower → wider) or `fdemote` (wider → narrower), selected type-directed
/// on the widths — the **primitive-op tier**, never a floor leaf, so the ISA
/// row-set is unchanged. The native IEEE widths (`f16`/`f32`/`f64`) have a
/// Cranelift float type; `f8` has none (it stores as a raw `i8`, `value.rs`),
/// so an `f8` conversion is an honest [`CodegenError::Backend`] — deferred, not
/// faked (`plan_values.md` §3a/A4). Same-width never reaches here (the pass
/// folds an identity pin away).
pub(super) fn apply_float_convert(
    fb: &mut FunctionBuilder,
    from: FloatWidth,
    to: FloatWidth,
    value: Value,
) -> Result<Value, CodegenError> {
    // Both endpoints must be a native Cranelift float type.
    let _ = float_ir_type(from)?;
    let target = float_ir_type(to)?;
    Ok(match to.byte_width().cmp(&from.byte_width()) {
        Ordering::Greater => fb.ins().fpromote(target, value),
        Ordering::Less => fb.ins().fdemote(target, value),
        Ordering::Equal => value,
    })
}

/// The **freestanding-native** Cranelift float type of a [`FloatWidth`] — the
/// widths whose `fdemote`/`fpromote` lower to a single SSE instruction with no
/// libcall (`f32`/`f64`), or an honest [`CodegenError::Backend`]. `f8` has no
/// IEEE-8 machine type at all (it is a raw byte); `f16` HAS an IR type but its
/// x86 conversion lowers to soft-float libcalls (`__truncsfhf2` / `__extendhfsf2`),
/// which a freestanding binary cannot link — so both are deferred, not faked
/// (`plan_values.md` §3a/A4; the honest f8/f16 wrinkle).
fn float_ir_type(width: FloatWidth) -> Result<Type, CodegenError> {
    match width {
        FloatWidth::F64 => Ok(types::F64),
        FloatWidth::F32 => Ok(types::F32),
        FloatWidth::F8 | FloatWidth::F16 => Err(CodegenError::Backend(
            "only f32/f64 width conversions have a freestanding-native op; f8/f16 are deferred"
                .to_owned(),
        )),
    }
}
