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

use ck_lower::floor_ir::{
    BinOp, ConstVal, ExprId, ExprKind, FieldBind, IntBinOp, LetBinding, Resolution,
};

use super::concat::emit_arg;
use super::{CodegenError, LocalSlots, UnitMainBody, list, record};

/// The word count of a bound `String` local — its `(ptr, len)` pair.
const STRING_WORDS: usize = 2;

/// Bind one `let <pattern> = <value>;` into the local slot map — the R2a simple
/// binder plus the R2c destructures. `parts` is `(binding, value, stmt_span)`:
///
/// - [`LetBinding::Simple`]`(Some)` — the R2a path: emit the initializer's
///   Cranelift word(s) ([`bind_value_words`]) and insert them under the local. A
///   bound local reads back exactly like a parameter (`emit_scalar_value` /
///   `emit_arg` handle either width), so the read path needs no new code.
/// - [`LetBinding::Record`] — an irrefutable record destructure: project each
///   field into its binder ([`emit_let_record`]), reusing the P2.2 layout.
/// - [`LetBinding::RestList`] — the pure `[..rest]` whole-list bind
///   ([`emit_let_rest`]): `rest` aliases the list value's word(s).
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
        LetBinding::Record(binds) => emit_let_record(fb, module, inputs, locals, value, binds),
        LetBinding::RestList(local) => emit_let_rest(fb, module, inputs, locals, value, *local),
    }
}

/// The Cranelift word(s) a `let` initializer binds: one `i64` for a scalar (`Int`
/// literal, integer arithmetic, an `Int`/variant local, a scalar call) via
/// [`record::emit_scalar_value`], the `(ptr, len)` pair for a `String` via
/// [`emit_arg`]. Shared by the simple `let x = e` and each destructured record
/// field (R2a/R2c).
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
    Ok(vec![record::emit_scalar_value(
        fb, module, inputs, locals, value,
    )?])
}

/// Bind an irrefutable record destructure `let Point { x, y } = <record>` (R2c):
/// materialize the RHS record's frame once ([`record::emit_record_addr`], no new
/// allocation beyond the record's own stack slot), re-derive its P2.2 field
/// layout, then project each destructured field into its binder's local
/// ([`record::project_field`] — the reusable primitive R2d reuses for a matched
/// variant payload). The RHS must be an inline record literal; a
/// non-literal-record RHS (a `let`-bound / projected record) is
/// [`CodegenError::Unsupported`] (the record-type layout would need driver
/// threading, deferred). A field name absent from the RHS layout — e.g. a
/// renaming field pattern whose binder name is not a field — is `Unsupported`,
/// never a guessed offset.
fn emit_let_record(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    value: ExprId,
    binds: &[FieldBind],
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(value);
    let ExprKind::Record { fields } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let base = record::emit_record_addr(fb, module, inputs, locals, value)?;
    let (plan, _size) = record::plan_fields(inputs, locals, fields, inputs.pointer)?;
    for bind in binds {
        let mut words = Vec::new();
        record::project_field(
            fb,
            inputs.pointer,
            &plan,
            bind.field_name,
            base,
            node.span,
            &mut words,
        )?;
        locals.insert(bind.local, words);
    }
    Ok(())
}

/// Bind the pure `[..rest]` whole-list pattern `let [..rest] = <list>` (R2c): the
/// rest binder aliases the entire list value — no per-element work, no new
/// allocation. The RHS is materialized once to its list value's word(s) (an
/// inline list literal to its arena buffer pointer via [`list::emit_list_buffer`])
/// and inserted under `rest`. A non-literal-list RHS is
/// [`CodegenError::Unsupported`] (run-path lists are only ever inline literals
/// today; a list-valued local/param is deferred with the full list-value slice).
fn emit_let_rest(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &mut LocalSlots,
    value: ExprId,
    local: LocalId,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(value);
    let ExprKind::List { .. } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let (buffer, _stride) = list::emit_list_buffer(fb, module, inputs, locals, value)?;
    locals.insert(local, vec![buffer]);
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
        ExprKind::Const(ConstVal::Str(_)) => true,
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
