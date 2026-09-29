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

use std::cmp::Ordering;

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{InstBuilder, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_span::Span;

use ck_hir::{IntOp, IntRefusal, LeafRepr};
use ck_lower::floor_ir::{ExprId, ExprKind, LetBinding, Resolution, ScalarBinOp};
use ck_lower::layout::{ClifRepr, ValueRepr};

use super::arg::emit_arg;
use super::{CodegenError, LocalSlots, UnitMainBody, value};

/// Bind one `let <pattern> = <value>;` into the local slot map. `parts` is
/// `(binding, value, stmt_span)`:
///
/// - [`LetBinding::Simple`]`(Some)` — the R2a path: emit the initializer's
///   Cranelift word(s) ([`value_words`]) and insert them under the local. A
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
            let words = value_words(fb, module, inputs, locals, value)?;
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

/// The Cranelift word(s) a value **binds into a slot** as: every word of a flat
/// descriptor ([`binds_flat_words`] — a `String`'s `(ptr, len)` pair among them)
/// via [`emit_arg`], one word for every scalar (`Int` literal, integer
/// arithmetic, a frame base pointer, a one-word `Load`, a scalar call) via
/// [`value::emit_scalar_value`].
///
/// This is the *register* word list, **not** the flattened call ABI: a record
/// stays in its frame and binds as its one base-pointer word (which is why a
/// `Ref` to a record local reads back as one value). Both slot-binding
/// positions share it — a `let` local ([`emit_let`]) and a **block param**, the
/// merge slot every `match` / `if` arm jumps its value into
/// (`super::emit_terminator`). Those are the same act, so they are the same
/// law; splitting them is what made a `String` unable to cross a branch merge
/// while a `String` `let` bound fine two lines above it.
pub(super) fn value_words(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    value: ExprId,
) -> Result<Vec<Value>, CodegenError> {
    if binds_flat_words(inputs, locals, value) {
        let mut words = Vec::new();
        emit_arg(fb, module, inputs, locals, value, &mut words)?;
        return Ok(words);
    }
    Ok(vec![value::emit_scalar_value(
        fb, module, inputs, locals, value,
    )?])
}

/// Whether a `let` initializer binds a **flat multi-word value** — one whose
/// words ARE the value — rather than a single scalar word. That is exactly the
/// [`ValueRepr::Flat`] descriptor law (a `String`'s `(position, len)`, a
/// `List`'s identical pair, a `Geo`'s two floats) plus the LC7 closure pair;
/// every other form is one word, INCLUDING a record, whose multi-word layout
/// lives behind a single frame base pointer.
///
/// A local reference answers from its bound slot width instead: the pass
/// already decided that local's shape when it bound it, and re-deriving it from
/// a type side-table that may not cover a synthetic local would be a second,
/// weaker answer to a settled question.
fn binds_flat_words(inputs: &UnitMainBody<'_>, locals: &LocalSlots, id: ExprId) -> bool {
    if let ExprKind::Ref(Resolution::Local(local)) = &inputs.body.expr(id).kind {
        return locals.get(local).is_some_and(|words| words.len() > 1);
    }
    value::value_repr(inputs, locals, id)
        .is_ok_and(|repr| matches!(repr, ValueRepr::Flat(_) | ValueRepr::Closure))
}

/// Apply one **primitive** scalar operator ([`ScalarBinOp`] + its [`LeafRepr`],
/// LC2/A3) to its already-emitted operand words — the ONE mechanical translator
/// for the generic [`ExprKind::ScalarOp`](ck_lower::floor_ir::ExprKind::ScalarOp).
/// The only branching is the write-once dispatch on the repr's class: float →
/// `fadd`/…/`fcmp`; int → `iadd`/…/`icmp` (signedness from the repr's `signed`
/// flag — an instruction pick, never a representation). A comparison yields an
/// `i8` `Bool`, so int and float compares read alike. Total; never a floor
/// leaf. `operands` is `(lhs, rhs)`.
pub(super) fn apply_scalar_op(
    fb: &mut FunctionBuilder,
    op: ScalarBinOp,
    ty: LeafRepr,
    operands: (Value, Value),
) -> Value {
    let (l, r) = operands;
    if ty.float {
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
        ScalarBinOp::Div if ty.signed => fb.ins().sdiv(l, r),
        ScalarBinOp::Div => fb.ins().udiv(l, r),
        ScalarBinOp::Refuses(int, why) => refuses(fb, (int, why), ty, (l, r)),
        cmp => fb.ins().icmp(int_condcode(cmp, ty.signed), l, r),
    }
}

/// Whether the integer operation `l int r` meets the refusal `why` at `ty`, as
/// a truth word: the run-time half of the exact fold (`ck_hir::fold_int`),
/// refusing exactly the operands it refuses. `+ - *` read the machine's
/// overflow flag, signed or unsigned per the repr; a signed division refuses
/// `MIN / -1`; a division or remainder refuses a zero divisor; a shift refuses
/// an amount the machine would mask, anything outside `0..size` read unsigned
/// (a negative amount is past the width too). The pairs are exactly
/// `IntOp::refusals`; the lowering asks for no other.
fn refuses(
    fb: &mut FunctionBuilder,
    (int, why): (IntOp, IntRefusal),
    ty: LeafRepr,
    operands: (Value, Value),
) -> Value {
    let (l, r) = operands;
    let signed = ty.signed;
    match (why, int) {
        (IntRefusal::DivideByZero, _) => fb.ins().icmp_imm(IntCC::Equal, r, 0),
        (IntRefusal::ShiftPastWidth, _) => {
            let width = i64::try_from(ty.size).unwrap_or(i64::MAX);
            fb.ins()
                .icmp_imm(IntCC::UnsignedGreaterThanOrEqual, r, width)
        }
        (IntRefusal::Overflow, IntOp::Add) if signed => fb.ins().sadd_overflow(l, r).1,
        (IntRefusal::Overflow, IntOp::Add) => fb.ins().uadd_overflow(l, r).1,
        (IntRefusal::Overflow, IntOp::Sub) if signed => fb.ins().ssub_overflow(l, r).1,
        (IntRefusal::Overflow, IntOp::Sub) => fb.ins().usub_overflow(l, r).1,
        (IntRefusal::Overflow, IntOp::Mul) if signed => fb.ins().smul_overflow(l, r).1,
        (IntRefusal::Overflow, IntOp::Mul) => fb.ins().umul_overflow(l, r).1,
        // The only other overflow is a signed quotient's, `MIN / -1`. The
        // immediates are the operand width's own bit patterns, as `iconst`
        // takes them: MIN is the top bit alone, -1 every bit.
        (IntRefusal::Overflow, _) => {
            let word = fb.func.dfg.value_type(l);
            let bits = word.bits();
            let ones = if bits >= 64 { -1 } else { (1i64 << bits) - 1 };
            let min = fb.ins().iconst(word, 1i64 << (bits - 1));
            let minus_one = fb.ins().iconst(word, ones);
            let at_min = fb.ins().icmp(IntCC::Equal, l, min);
            let by_minus_one = fb.ins().icmp(IntCC::Equal, r, minus_one);
            fb.ins().band(at_min, by_minus_one)
        }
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
        ScalarBinOp::Add
        | ScalarBinOp::Sub
        | ScalarBinOp::Mul
        | ScalarBinOp::Div
        | ScalarBinOp::Refuses(..) => {
            unreachable!("arithmetic op is not a float comparison")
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
        ScalarBinOp::Add
        | ScalarBinOp::Sub
        | ScalarBinOp::Mul
        | ScalarBinOp::Div
        | ScalarBinOp::Refuses(..) => {
            unreachable!("arithmetic op or refusal test is not an icmp")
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
    from: LeafRepr,
    to: LeafRepr,
    value: Value,
) -> Value {
    let target = value::clif_type(ClifRepr::of_leaf(to));
    match (from.float, to.float) {
        (true, true) => match to.byte_width().cmp(&from.byte_width()) {
            Ordering::Greater => fb.ins().fpromote(target, value),
            Ordering::Less => fb.ins().fdemote(target, value),
            Ordering::Equal => value,
        },
        (false, false) => match to.byte_width().cmp(&from.byte_width()) {
            Ordering::Greater if from.signed => fb.ins().sextend(target, value),
            Ordering::Greater => fb.ins().uextend(target, value),
            Ordering::Less => fb.ins().ireduce(target, value),
            Ordering::Equal => value,
        },
        _ => unreachable!("float↔int scalar conversion has no producer (B1)"),
    }
}
