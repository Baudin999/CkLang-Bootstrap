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
use cranelift_codegen::ir::{InstBuilder, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_span::Span;

use ck_lower::floor_ir::{BinOp, ConstVal, ExprId, ExprKind, LetBinding, Resolution, ScalarBinOp};
use ck_lower::layout::{ScalarTy, ValueRepr};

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

/// Apply one **primitive** scalar operator ([`ScalarBinOp`] + its [`ScalarTy`],
/// LC2/A3) to its already-emitted operand words — the ONE mechanical translator
/// for the generic [`ExprKind::ScalarOp`](ck_lower::floor_ir::ExprKind::ScalarOp).
/// The only branching is the write-once dispatch on the tag's class: float →
/// `fadd`/…/`fcmp`; int → `iadd`/…/`icmp` (signedness from the tag). A comparison
/// yields an `i8` `Bool`, so int and float compares read alike. Total (integer
/// `Div` has no fold today — its `sdiv`/`udiv` arm is dead but keeps the B1 tier
/// total); never a floor leaf. `operands` is `(lhs, rhs)`.
pub(super) fn apply_scalar_op(
    fb: &mut FunctionBuilder,
    op: ScalarBinOp,
    ty: ScalarTy,
    operands: (Value, Value),
) -> Value {
    let (l, r) = operands;
    if ty.is_float() {
        return match op {
            ScalarBinOp::Add => fb.ins().fadd(l, r),
            ScalarBinOp::Sub => fb.ins().fsub(l, r),
            ScalarBinOp::Mul => fb.ins().fmul(l, r),
            ScalarBinOp::Div => fb.ins().fdiv(l, r),
            cmp => fb.ins().fcmp(float_condcode(cmp), l, r),
        };
    }
    match op {
        ScalarBinOp::Add => fb.ins().iadd(l, r),
        ScalarBinOp::Sub => fb.ins().isub(l, r),
        ScalarBinOp::Mul => fb.ins().imul(l, r),
        ScalarBinOp::Div if ty.is_signed() => fb.ins().sdiv(l, r),
        ScalarBinOp::Div => fb.ins().udiv(l, r),
        cmp => fb.ins().icmp(int_condcode(cmp, ty.is_signed()), l, r),
    }
}

/// The ordered `fcmp` condition one comparison [`ScalarBinOp`] selects. Only a
/// comparison variant reaches here (the arithmetic ops are matched before the
/// `cmp` catch-all in [`apply_scalar_op`]).
fn float_condcode(op: ScalarBinOp) -> FloatCC {
    match op {
        ScalarBinOp::Eq => FloatCC::Equal,
        ScalarBinOp::Ne => FloatCC::NotEqual,
        ScalarBinOp::Lt => FloatCC::LessThan,
        ScalarBinOp::Gt => FloatCC::GreaterThan,
        ScalarBinOp::Le => FloatCC::LessThanOrEqual,
        ScalarBinOp::Ge => FloatCC::GreaterThanOrEqual,
        ScalarBinOp::Add | ScalarBinOp::Sub | ScalarBinOp::Mul | ScalarBinOp::Div => {
            unreachable!("arithmetic op is not a comparison")
        }
    }
}

/// The `icmp` condition one comparison [`ScalarBinOp`] selects, signed or
/// unsigned per the tag. Signed matches the pre-B0 behavior (every folded
/// integer op was `Int`-tagged = signed); the unsigned arm is dead until the
/// B1 unsigned-width tier. Only a comparison variant reaches here.
fn int_condcode(op: ScalarBinOp, signed: bool) -> IntCC {
    match op {
        ScalarBinOp::Eq => IntCC::Equal,
        ScalarBinOp::Ne => IntCC::NotEqual,
        ScalarBinOp::Lt if signed => IntCC::SignedLessThan,
        ScalarBinOp::Lt => IntCC::UnsignedLessThan,
        ScalarBinOp::Gt if signed => IntCC::SignedGreaterThan,
        ScalarBinOp::Gt => IntCC::UnsignedGreaterThan,
        ScalarBinOp::Le if signed => IntCC::SignedLessThanOrEqual,
        ScalarBinOp::Le => IntCC::UnsignedLessThanOrEqual,
        ScalarBinOp::Ge if signed => IntCC::SignedGreaterThanOrEqual,
        ScalarBinOp::Ge => IntCC::UnsignedGreaterThanOrEqual,
        ScalarBinOp::Add | ScalarBinOp::Sub | ScalarBinOp::Mul | ScalarBinOp::Div => {
            unreachable!("arithmetic op is not a comparison")
        }
    }
}

/// Apply a **primitive** scalar repr conversion
/// ([`ExprKind::ScalarConvert`](ck_lower::floor_ir::ExprKind::ScalarConvert),
/// A4/A4b/B1) to an already-emitted source word: the single mechanical Cranelift
/// op from the `(from, to)` tags' **repr** footprints, dispatched write-once on
/// the tag class —
///
/// - **float → float** (A4/A4b): `fpromote` (narrower → wider) / `fdemote`
///   (wider → narrower) / **identity** (same repr).
/// - **int → int** (B1): a *widen* uses the **source**'s signedness —
///   `sextend` for a signed source, `uextend` for an unsigned one — a *narrow*
///   is `ireduce`, and a same-repr (signedness-only reinterpret) is identity.
///
/// The identity arms are dead in practice — `convert_lower` folds a same-repr
/// pin to the bare `Ref` — but keep the seam total. A **float↔int** pin has no
/// producer (`convert_lower` never emits a cross-class `ScalarConvert`), so it
/// is [`unreachable!`], not a new path. Never a floor leaf.
pub(super) fn apply_scalar_convert(
    fb: &mut FunctionBuilder,
    from: ScalarTy,
    to: ScalarTy,
    value: Value,
) -> Value {
    let target = value::clif_type(to.clif());
    match (from.is_float(), to.is_float()) {
        (true, true) => match to.byte_width().cmp(&from.byte_width()) {
            Ordering::Greater => fb.ins().fpromote(target, value),
            Ordering::Less => fb.ins().fdemote(target, value),
            Ordering::Equal => value,
        },
        (false, false) => match to.byte_width().cmp(&from.byte_width()) {
            Ordering::Greater if from.is_signed() => fb.ins().sextend(target, value),
            Ordering::Greater => fb.ins().uextend(target, value),
            Ordering::Less => fb.ins().ireduce(target, value),
            Ordering::Equal => value,
        },
        _ => unreachable!("float↔int scalar conversion has no producer (B1)"),
    }
}
