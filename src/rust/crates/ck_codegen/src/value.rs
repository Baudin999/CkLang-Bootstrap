//! The **value / memory-primitive emitter** — the mechanical Floor-value →
//! Cranelift walk every emit site shares, plus the LC3 memory primitives.
//!
//! This module replaced `record.rs` at LC3: record construction, projection,
//! destructure, and `with`-update are desugared **in the pass**
//! (`ck_lower::lower::record_lower`), so what arrives here is primitive —
//! [`ExprKind::FrameAlloc`] maps 1:1 to a Cranelift stack slot,
//! [`ExprKind::Load`] / [`ExprKind::Store`] to loads/stores at pass-computed
//! offsets, [`ExprKind::Offset`] to `base + index * stride`. **No offset or
//! width is derived here**: the layout law lives in [`ck_lower::layout`] and
//! the transitional list/mock paths import it ([`value_repr`] /
//! [`value_width`] are thin span-erroring wrappers over it).
//!
//! [`emit_scalar_value`] is the one-word value walk (the `Assert` operands,
//! branch conditions, `let` scalars, call leaves); [`store_value_at`] the
//! static-frame writer the transitional list/mock tier still stores records
//! through (LC4 retires it); [`emit_field_values`] the residual `FieldAccess`
//! path — mock-state region reads only, since every frame-record projection
//! now arrives as a `Load`.

use cranelift_codegen::ir::{
    InstBuilder, MemFlags, StackSlotData, StackSlotKind, Type, Value, types,
};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_hir::LocalId;
use ck_span::Span;

use ck_lower::floor_ir::{self, ExprId, ExprKind, Resolution, UnOp};
use ck_lower::layout::{self, RecordLayout, ValueRepr};

use super::binding::{apply_int_binop, apply_scalar_op};
use super::concat::emit_arg;
use super::strings::emit_scalar_const;
use super::{CodegenError, LocalSlots, UnitMainBody};

/// Log2 of a frame word's alignment: every value word (an `i64` or a pointer)
/// is 8-byte aligned, and `2^3 == 8`, so a contiguous layout is also aligned.
const FIELD_ALIGN_SHIFT: u8 = 3;

/// The Cranelift value types one [`ValueRepr`] loads/stores as, in order —
/// the *type* half of the representation (its widths/offsets live in
/// [`ck_lower::layout`], never re-derived here). An `Int` / bare variant is
/// one `i64`; a `String` the `(ptr, len)` pair; a `List` value one
/// buffer-pointer word.
pub(super) fn repr_types(repr: ValueRepr, pointer: Type) -> Vec<Type> {
    match repr {
        ValueRepr::Int | ValueRepr::Variant => vec![types::I64],
        ValueRepr::Str => vec![pointer, pointer],
        ValueRepr::ListPtr => vec![pointer],
    }
}

/// A byte offset as a Cranelift store/load offset. Frames are bounded (their
/// size composes from field bounds — `arenas.md`), so a real offset always
/// fits `i32`; the saturating fallback mirrors the `TYPE::MAX` idiom the
/// sibling size conversions use.
pub(super) fn word_offset(cursor: u32) -> i32 {
    i32::try_from(cursor).unwrap_or(i32::MAX)
}

/// The frame representation of one Floor value — the shared
/// [`layout::value_repr`] shape law, fed by the emit walk's bound local
/// widths, erroring at the node's span when the value is outside the law.
pub(super) fn value_repr(
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<ValueRepr, CodegenError> {
    let words = |local: LocalId| locals.get(&local).map(Vec::len);
    layout::value_repr(inputs.body, id, &words)
        .ok_or(CodegenError::Unsupported(inputs.body.expr(id).span))
}

/// The byte width of one Floor value in the static frame layout — the shared
/// [`layout::value_width`] law (a record literal is its planned sum; this is
/// the transitional list element stride, P2.4/E4).
pub(super) fn value_width(
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<u32, CodegenError> {
    let words = |local: LocalId| locals.get(&local).map(Vec::len);
    layout::value_width(inputs.body, id, &words)
        .ok_or(CodegenError::Unsupported(inputs.body.expr(id).span))
}

/// Plan a transitional record literal's frame via the shared
/// [`layout::plan_record_fields`] law (the list/mock tier's element layout).
pub(super) fn plan_fields(
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    fields: &[floor_ir::FieldInit],
    span: Span,
) -> Result<RecordLayout, CodegenError> {
    let words = |local: LocalId| locals.get(&local).map(Vec::len);
    layout::plan_record_fields(inputs.body, fields, &words).ok_or(CodegenError::Unsupported(span))
}

/// Emit one **scalar** (single-word) value with full codegen context — the
/// value form an `Assert` operand, a branch condition, a `let` scalar, or a
/// memory-primitive address takes. Each arm is a mechanical 1:1 map; a
/// multi-word value (a `String` pair) in scalar position is an honest
/// [`CodegenError::Unsupported`].
pub(super) fn emit_scalar_value(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let node = inputs.body.expr(id);
    match &node.kind {
        // A folded constant (LC2): an `Int` / `Bool` immediate is one word.
        ExprKind::Const(c) => emit_scalar_const(fb, c, node.span),
        // A bare-variant reference (`Color::Red`) is its integer tag (P2.3).
        ExprKind::Ref(Resolution::Variant(type_id)) => {
            let tag = inputs
                .variants
                .lookup(*type_id)
                .ok_or(CodegenError::Unsupported(node.span))?;
            Ok(fb.ins().iconst(types::I64, tag))
        }
        ExprKind::Ref(Resolution::Local(local_id)) => {
            match locals.get(local_id).map(Vec::as_slice) {
                Some([value]) => Ok(*value),
                _ => Err(CodegenError::Unsupported(node.span)),
            }
        }
        // The primitive scalar tier (LC2): 1:1 Cranelift ops.
        ExprKind::IntOp { op, a, b } => {
            let l = emit_scalar_value(fb, module, inputs, locals, *a)?;
            let r = emit_scalar_value(fb, module, inputs, locals, *b)?;
            Ok(apply_scalar_op(fb, *op, (l, r)))
        }
        // The transitional `BinaryOp` (an untyped body's operator — the mock
        // sliver): shape-dispatched as integer arithmetic in scalar position.
        ExprKind::BinaryOp { op, lhs, rhs } => {
            let l = emit_scalar_value(fb, module, inputs, locals, *lhs)?;
            let r = emit_scalar_value(fb, module, inputs, locals, *rhs)?;
            apply_int_binop(fb, *op, (l, r), node.span)
        }
        ExprKind::UnaryOp {
            op: UnOp::Neg,
            operand,
        } => {
            let v = emit_scalar_value(fb, module, inputs, locals, *operand)?;
            Ok(fb.ins().ineg(v))
        }
        // A call in value position (FS4): a machine-op / syscall leaf or a
        // value-returning user fn — one scalar word.
        ExprKind::Call { .. } => super::call::emit_call_value(fb, module, inputs, locals, id),
        // The LC3 memory primitives — mechanical.
        ExprKind::FrameAlloc { size } => Ok(emit_frame_addr(fb, inputs.pointer, *size)),
        ExprKind::Load { .. } => {
            let mut values = Vec::new();
            emit_load_words(fb, module, inputs, locals, id, &mut values)?;
            single_value(&values, node.span)
        }
        ExprKind::Offset { .. } => emit_offset_value(fb, module, inputs, locals, id),
        // The residual transitional reads (mock regions / list elements).
        ExprKind::FieldAccess { .. } => {
            let mut values = Vec::new();
            emit_field_values(fb, module, inputs, locals, id, &mut values)?;
            single_value(&values, node.span)
        }
        ExprKind::Index { .. } => {
            let mut values = Vec::new();
            super::list::emit_index_values(fb, module, inputs, locals, id, &mut values)?;
            single_value(&values, node.span)
        }
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}

/// The single Cranelift value of a scalar-shaped emission, or an
/// [`CodegenError::Unsupported`] when the value is not scalar (a `String` is
/// two words).
fn single_value(values: &[Value], span: Span) -> Result<Value, CodegenError> {
    if let [value] = values {
        return Ok(*value);
    }
    Err(CodegenError::Unsupported(span))
}

/// Emit a [`ExprKind::FrameAlloc`] — the pass's frame-local placement decision,
/// mapped mechanically to a Cranelift stack slot; yields the slot's base
/// pointer. A zero-size frame still gets a valid, addressable slot (min 1 byte).
/// The pass allocates each `FrameAlloc` node exactly once (as a `let`-bound
/// value), so the slot is created once per construction.
fn emit_frame_addr(fb: &mut FunctionBuilder, pointer: Type, size: u32) -> Value {
    let data = StackSlotData::new(StackSlotKind::ExplicitSlot, size.max(1), FIELD_ALIGN_SHIFT);
    let slot = fb.create_sized_stack_slot(data);
    fb.ins().stack_addr(pointer, slot, 0)
}

/// Emit a [`ExprKind::Load`]'s word(s) into `out`: the base address, then one
/// load per repr word at the pass-computed offset — an `Int` field one `i64`,
/// a `String` field its `(ptr, len)` pair.
pub(super) fn emit_load_words(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(id);
    let ExprKind::Load { addr, offset, repr } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let base = emit_scalar_value(fb, module, inputs, locals, *addr)?;
    let mut off = word_offset(*offset);
    for ty in repr_types(*repr, inputs.pointer) {
        out.push(fb.ins().load(ty, MemFlags::trusted(), base, off));
        off += word_offset(ty.bytes());
    }
    Ok(())
}

/// Emit a [`ExprKind::Store`] (effect position): the base address, then the
/// value's word(s) written consecutively from the pass-computed offset —
/// through the shared static-frame writer, so a transitional record / list
/// value stores exactly as it does in the list/mock tier.
pub(super) fn emit_store(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(id);
    let ExprKind::Store {
        addr,
        offset,
        value,
    } = &node.kind
    else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let base = emit_scalar_value(fb, module, inputs, locals, *addr)?;
    store_value_at(
        fb,
        module,
        inputs,
        locals,
        *value,
        base,
        word_offset(*offset),
    )
}

/// Emit a [`ExprKind::Offset`] — `base + index * stride`, the strided element
/// address (mechanical; its first pass-side producer is the LC4 list tier).
fn emit_offset_value(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let node = inputs.body.expr(id);
    let ExprKind::Offset {
        base,
        index,
        stride,
    } = &node.kind
    else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let b = emit_scalar_value(fb, module, inputs, locals, *base)?;
    let i = emit_scalar_value(fb, module, inputs, locals, *index)?;
    let stride_val = fb.ins().iconst(types::I64, i64::from(*stride));
    let byte_offset = fb.ins().imul(i, stride_val);
    Ok(fb.ins().iadd(b, byte_offset))
}

/// Store one value's word(s) into a base pointer at `base_offset` — the write
/// half of the static frame layout, retained for the **transitional** tier
/// (list element storage, the mock-region init, `.append`; LC4 retires it). A
/// transitional **record** literal stores its fields at their planned
/// sub-offsets (layout imported from the pass — [`plan_fields`]); a **list**
/// stores its single buffer-pointer word; every other value materializes its
/// word list via [`emit_arg`] and stores consecutively.
pub(super) fn store_value_at(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
    base: Value,
    base_offset: i32,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(id);
    if let ExprKind::Record { fields } = &node.kind {
        let plan = plan_fields(inputs, locals, fields, node.span)?;
        for (slot, field) in plan.fields.iter().zip(fields) {
            let offset = base_offset + word_offset(slot.offset);
            store_value_at(fb, module, inputs, locals, field.value, base, offset)?;
        }
        return Ok(());
    }
    if let ExprKind::List { .. } = &node.kind {
        let (buffer, _stride) = super::list::emit_list_buffer(fb, module, inputs, locals, id)?;
        fb.ins()
            .store(MemFlags::trusted(), buffer, base, base_offset);
        return Ok(());
    }
    let mut values = Vec::new();
    emit_arg(fb, module, inputs, locals, id, &mut values)?;
    let mut offset = base_offset;
    for value in values {
        fb.ins().store(MemFlags::trusted(), value, base, offset);
        offset += word_offset(fb.func.dfg.value_type(value).bytes());
    }
    Ok(())
}

/// Project a **transitional** `FieldAccess`, appending its value word(s) to
/// `out`. Since LC3 every frame-record projection desugars to a `Load` in the
/// pass, so only the codegen-owned receivers remain: a mock-state region
/// field (`s.count`, E3), a record element of a region list
/// (`s.entries[0].message`, E5), and a record element of an inline list
/// literal (`xs[0].field`, P2.4). Anything else is an honest error.
pub(super) fn emit_field_values(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    access_id: ExprId,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(access_id);
    let ExprKind::FieldAccess {
        receiver,
        field_name,
    } = &node.kind
    else {
        return Err(CodegenError::Unsupported(node.span));
    };
    if super::mock_state::try_emit_region_field(fb, module, inputs, *receiver, *field_name, out)? {
        return Ok(());
    }
    if super::list::try_emit_region_record_field(fb, module, inputs, locals, access_id, out)? {
        return Ok(());
    }
    if super::list::try_emit_list_record_field(fb, module, inputs, locals, access_id, out)? {
        return Ok(());
    }
    Err(CodegenError::Unsupported(node.span))
}

/// Recursively emit the Cranelift value of one **context-free** Floor IR
/// expression (no locals, no maps): a `Const` scalar, a primitive `IntOp`, a
/// transitional `BinaryOp` (an untyped body's operator), and prefix `-` — the
/// `-> Int` literal/arith entry's walk ([`super::emit_object`]).
pub(super) fn emit_value(
    fb: &mut FunctionBuilder,
    body: &floor_ir::Body,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let node = body.expr(id);
    match &node.kind {
        ExprKind::Const(c) => emit_scalar_const(fb, c, node.span),
        ExprKind::IntOp { op, a, b } => {
            let l = emit_value(fb, body, *a)?;
            let r = emit_value(fb, body, *b)?;
            Ok(apply_scalar_op(fb, *op, (l, r)))
        }
        ExprKind::BinaryOp { op, lhs, rhs } => {
            let l = emit_value(fb, body, *lhs)?;
            let r = emit_value(fb, body, *rhs)?;
            apply_int_binop(fb, *op, (l, r), node.span)
        }
        ExprKind::UnaryOp {
            op: UnOp::Neg,
            operand,
        } => {
            let v = emit_value(fb, body, *operand)?;
            Ok(fb.ins().ineg(v))
        }
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}
