//! Run-path `let` bindings + shared integer-operator application (slice R2a).
//!
//! A `let x = <expr>;` in a run-path body binds its initializer's Cranelift
//! word(s) into the body's [`LocalSlots`] map, so later statements and the block
//! tail read `x` back exactly like a parameter — the read path
//! ([`record::emit_scalar_value`] / [`emit_arg`]'s `Ref`-to-local arms) is
//! unchanged. This module owns the *write* half ([`emit_let`]) and the width
//! classifier ([`let_binds_string`]) that decides a scalar (`Int`, one word) from
//! a `String` (`(ptr, len)`, two words) initializer.
//!
//! It also owns [`apply_int_binop`], the integer-operator application shared by
//! the context-free [`super::emit_value`] and the locals-aware
//! [`record::emit_scalar_value`] — factored here so arithmetic reads identically
//! whether or not an operand is a `let`-bound local. `if`/`match`/`for` and
//! compound-pattern bindings are out of R2a's frame (R2b and later).

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{InstBuilder, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_hir::LocalId;
use ck_span::Span;

use crate::floor_ir::{BinOp, ExprId, ExprKind, Lit, Resolution};

use super::concat::emit_arg;
use super::{CodegenError, LocalSlots, UnitMainBody, record};

/// The word count of a bound `String` local — its `(ptr, len)` pair.
const STRING_WORDS: usize = 2;

/// Bind one `let <binder> = <value>;` into the local slot map (R2a): emit the
/// initializer's Cranelift word(s) — one `i64` for a scalar (`Int` literal,
/// integer arithmetic, an `Int`/variant local, a scalar call) via
/// [`record::emit_scalar_value`], the `(ptr, len)` pair for a `String` via
/// [`emit_arg`] — then insert them under the bound [`LocalId`]. Reading the local
/// back needs no new code: a bound local reads exactly like a parameter (the
/// `Ref`-to-local path in `emit_scalar_value` / `emit_arg` handles either width).
///
/// `parts` is `(binder, value, stmt_span)`. A `None` binder is a compound pattern
/// the front-end has not yet lowered to a simple `LocalId` — it stays a real
/// [`CodegenError::Unsupported`] rather than silently dropping the binding.
pub(super) fn emit_let(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    parts: (Option<LocalId>, ExprId, Span),
) -> Result<(), CodegenError> {
    let (binder, value, span) = parts;
    let Some(local) = binder else {
        return Err(CodegenError::Unsupported(span));
    };
    let words = if let_binds_string(inputs, locals, value) {
        let mut words = Vec::new();
        emit_arg(fb, module, inputs, locals, value, &mut words)?;
        words
    } else {
        vec![record::emit_scalar_value(
            fb, module, inputs, locals, value,
        )?]
    };
    locals.insert(local, words);
    Ok(())
}

/// Whether a `let` initializer binds a multi-word `String` value (its
/// `(ptr, len)` pair) rather than a single scalar word. A `String` literal, a
/// reference to a two-word `String` local, or a `+` concatenation whose left
/// operand is `String`-shaped is multi-word; every other form (an `Int` literal,
/// integer arithmetic, an `Int`/variant local, a scalar call) is one word. The
/// `+` recursion is what tells a `String` concatenation from integer addition —
/// the same operator, disambiguated by operand shape, because the run-path floor
/// type side-table is empty here (`fn_main` lowers with no `TypeckResults`).
fn let_binds_string(inputs: &UnitMainBody<'_>, locals: &LocalSlots, id: ExprId) -> bool {
    match &inputs.body.expr(id).kind {
        ExprKind::Lit(Lit::Str) => true,
        ExprKind::Ref(Resolution::Local(local)) => {
            locals.get(local).map(Vec::len) == Some(STRING_WORDS)
        }
        ExprKind::BinaryOp {
            op: BinOp::Add,
            lhs,
            ..
        } => let_binds_string(inputs, locals, *lhs),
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
/// [`record::emit_scalar_value`] so arithmetic + comparison read the same whether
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
