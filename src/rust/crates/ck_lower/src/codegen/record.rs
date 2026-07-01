//! Record construction + field projection lowering (slice P2.2).
//!
//! A record is **static frame layout** (`docs/impl/memory-model/arenas.md`): a
//! fixed slot whose size is the *sum of its fields'* sizes, each field at a
//! compile-time-known offset — no header, no GC, no per-object free (it lives in
//! the arena / stack frame and is reclaimed with it). This module lowers the two
//! record forms over that layout:
//!
//! - **Construction** `R { f: e, … }` — place a transient record in a Cranelift
//!   stack slot, evaluate each field, and store it at its offset
//!   ([`emit_record_addr`]). The storage is reached through a *base pointer*, so
//!   the same store/load code places a record in the actor arena — swap the
//!   `stack_addr` origin for a `ck_rt_alloc` — when a later slice stores one in
//!   actor state or a collection. Nothing here is stack-specific but the base's
//!   origin.
//! - **Projection** `r.field` — compute the field's offset from the receiver
//!   record's layout and load the value(s) there ([`emit_field_values`]): an
//!   `Int` field is one `i64`, a `String` field the `(ptr, len)` pair.
//!
//! A field's representation (hence its size + value count) is read from its
//! value form — an `Int` literal, a `String` literal / concatenation, or a
//! reference to an `Int` / `String` local — the *same* value frame [`emit_arg`]
//! materializes; offsets are the running byte sum of those in field order. There
//! is no inference: an `Int` value is one `i64`, a `String` value the two
//! pointer-width `(ptr, len)` words, exactly as they cross a call.

use cranelift_codegen::ir::{
    InstBuilder, MemFlags, StackSlotData, StackSlotKind, Type, Value, types,
};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_hir::Symbol;
use ck_span::Span;

use crate::floor_ir::{BinOp, ExprId, ExprKind, FieldInit, Lit, Resolution};

use super::concat::emit_arg;
use super::{CodegenError, LocalSlots, UnitMainBody, emit_value};

/// Log2 of a record field word's alignment: every field word (an `i64` or a
/// pointer) is 8-byte aligned, and `2^3 == 8`, so a contiguous layout is also an
/// aligned one.
const FIELD_ALIGN_SHIFT: u8 = 3;

/// The machine-word count of a scalar (`Int`) field — one `i64`.
const SCALAR_WORDS: usize = 1;

/// The machine-word count of a `String` field — the `(ptr, len)` pair.
const STRING_WORDS: usize = 2;

/// A record field's runtime representation — the shape it occupies in the frame
/// layout and the Cranelift value list it stores / loads as. `Int` is one `i64`;
/// `String` is the `(ptr, len)` pair (two pointer-width words), matching a
/// `String` argument's `emit_arg` materialization.
#[derive(Clone, Copy)]
enum FieldRepr {
    Int,
    Str,
    /// A bare-variant field (`level: Color`): its discriminant **tag**, one
    /// `i64` word (P2.3) — the max-of-cases layout collapsing to a tag when
    /// every case is empty (`docs/impl/memory-model/arenas.md`).
    Variant,
}

impl FieldRepr {
    /// The Cranelift value types this field stores / loads as, in order. Their
    /// byte widths sum to the field's size, so the layout advances by iterating
    /// them (no separate size table). An `Int` and a bare `Variant` are each one
    /// `i64`; a `String` is the `(ptr, len)` pair.
    fn value_types(self, pointer: Type) -> Vec<Type> {
        match self {
            Self::Int | Self::Variant => vec![types::I64],
            Self::Str => vec![pointer, pointer],
        }
    }
}

/// One planned field slot: its name (to match a projection), its value
/// expression (to evaluate at construction), its byte offset within the record
/// frame, and its representation.
struct FieldPlan {
    name: Symbol,
    value: ExprId,
    offset: i32,
    repr: FieldRepr,
}

/// Read a field value's runtime representation from its Floor IR form — the same
/// value frame `emit_arg` lowers. An `Int` literal is one `i64`; a `String`
/// literal or `String` concatenation (`+` in value position, per `emit_arg`) is
/// the pair; a reference to a local takes the local's word count. Any other form
/// is outside this slice's field frame.
fn value_repr(
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<FieldRepr, CodegenError> {
    let node = inputs.body.expr(id);
    if let ExprKind::Lit(Lit::Int) = &node.kind {
        return Ok(FieldRepr::Int);
    }
    if let ExprKind::Lit(Lit::Str) = &node.kind {
        return Ok(FieldRepr::Str);
    }
    if let ExprKind::BinaryOp { op: BinOp::Add, .. } = &node.kind {
        return Ok(FieldRepr::Str);
    }
    if let ExprKind::Ref(Resolution::Variant(_)) = &node.kind {
        return Ok(FieldRepr::Variant);
    }
    if let ExprKind::Ref(Resolution::Local(local_id)) = &node.kind {
        return local_repr(locals, *local_id, node.span);
    }
    Err(CodegenError::Unsupported(node.span))
}

/// The representation of a `Ref`-to-local field value, read from the local's
/// bound word count: one word is an `Int`, two the `(ptr, len)` `String` pair.
fn local_repr(
    locals: &LocalSlots,
    local_id: ck_hir::LocalId,
    span: Span,
) -> Result<FieldRepr, CodegenError> {
    let width = locals.get(&local_id).map(Vec::len);
    if width == Some(SCALAR_WORDS) {
        return Ok(FieldRepr::Int);
    }
    if width == Some(STRING_WORDS) {
        return Ok(FieldRepr::Str);
    }
    Err(CodegenError::Unsupported(span))
}

/// Compute a record's frame layout from its fields, in source order: each field
/// takes the next contiguous slot, offset = the running byte sum of the fields
/// before it (all field words are 8-byte-aligned on the host, so contiguous is
/// also aligned). Returns the plan and the total size in bytes.
fn plan_fields(
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    fields: &[FieldInit],
    pointer: Type,
) -> Result<(Vec<FieldPlan>, u32), CodegenError> {
    let mut plan = Vec::with_capacity(fields.len());
    let mut cursor: u32 = 0;
    for field in fields {
        let repr = value_repr(inputs, locals, field.value)?;
        plan.push(FieldPlan {
            name: field.name,
            value: field.value,
            offset: word_offset(cursor),
            repr,
        });
        for ty in repr.value_types(pointer) {
            cursor += ty.bytes();
        }
    }
    Ok((plan, cursor))
}

/// A byte cursor as a Cranelift store/load offset. Record frames are bounded
/// (their size composes from field bounds — `arenas.md`), so a real offset
/// always fits `i32`; the saturating fallback mirrors the `TYPE::MAX` idiom the
/// sibling `strings` / `concat` / `user_fn` size conversions use.
fn word_offset(cursor: u32) -> i32 {
    i32::try_from(cursor).unwrap_or(i32::MAX)
}

/// Lower a record construction to a base pointer over its populated frame:
/// compute the layout, reserve a stack slot of the summed size, materialize each
/// field's value(s) (reusing [`emit_arg`]), and store them at the field's offset.
/// The record is reached through the returned pointer — swap `stack_addr` for an
/// arena `ck_rt_alloc` to place the same layout in the actor arena.
pub(super) fn emit_record_addr(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    record_id: ExprId,
) -> Result<Value, CodegenError> {
    let node = inputs.body.expr(record_id);
    let ExprKind::Record { fields } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let (plan, size) = plan_fields(inputs, locals, fields, inputs.pointer)?;
    // A zero-field record still needs a valid, addressable slot (min 1 byte).
    let slot_bytes = size.max(1);
    let data = StackSlotData::new(StackSlotKind::ExplicitSlot, slot_bytes, FIELD_ALIGN_SHIFT);
    let slot = fb.create_sized_stack_slot(data);
    let base = fb.ins().stack_addr(inputs.pointer, slot, word_offset(0));
    for field in &plan {
        let mut values = Vec::new();
        emit_arg(fb, module, inputs, locals, field.value, &mut values)?;
        let mut offset = field.offset;
        for value in values {
            fb.ins().store(MemFlags::trusted(), value, base, offset);
            offset += word_offset(fb.func.dfg.value_type(value).bytes());
        }
    }
    Ok(base)
}

/// Project a record field, appending its value(s) to `out`: build the receiver
/// record, find the named field in the layout, and load the value(s) at its
/// offset — one `i64` for an `Int` field, the `(ptr, len)` pair for a `String`.
/// The receiver must be a record construction (inline records only this slice —
/// `let`-bound receivers are R2).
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
    let base = emit_record_addr(fb, module, inputs, locals, *receiver)?;
    let receiver_node = inputs.body.expr(*receiver);
    let ExprKind::Record { fields } = &receiver_node.kind else {
        return Err(CodegenError::Unsupported(receiver_node.span));
    };
    let (plan, _size) = plan_fields(inputs, locals, fields, inputs.pointer)?;
    let field = plan
        .iter()
        .find(|f| f.name == *field_name)
        .ok_or(CodegenError::Unsupported(node.span))?;
    let mut offset = field.offset;
    for ty in field.repr.value_types(inputs.pointer) {
        out.push(fb.ins().load(ty, MemFlags::trusted(), base, offset));
        offset += word_offset(ty.bytes());
    }
    Ok(())
}

/// Emit one **scalar** value with full codegen context — the value form an
/// `Assert::equal` / `Assert::check` operand takes (P2.2 extends P2.1 from bare
/// literals to record projections). A projected `Int` field or an `Int` local
/// yields its single `i64`; a `String`-shaped field is not a scalar operand this
/// slice (`String ==` is P2.5). Every other form (literals, arithmetic, `==`)
/// falls through to the context-free [`emit_value`].
pub(super) fn emit_scalar_value(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let node = inputs.body.expr(id);
    if let ExprKind::FieldAccess { .. } = &node.kind {
        let mut values = Vec::new();
        emit_field_values(fb, module, inputs, locals, id, &mut values)?;
        return single_value(&values, node.span);
    }
    // A bare-variant reference (`Color::Red`) is its integer tag — a single
    // `i64` word (P2.3), so it is a scalar `Assert::equal` operand and variant
    // `==` (via `emit_equal`'s `icmp`) reads the two tags here.
    if let ExprKind::Ref(Resolution::Variant(type_id)) = &node.kind {
        let tag = inputs
            .variants
            .lookup(*type_id)
            .ok_or(CodegenError::Unsupported(node.span))?;
        return Ok(fb.ins().iconst(types::I64, tag));
    }
    if let ExprKind::Ref(Resolution::Local(local_id)) = &node.kind {
        if let Some([value]) = locals.get(local_id).map(Vec::as_slice) {
            return Ok(*value);
        }
        return Err(CodegenError::Unsupported(node.span));
    }
    emit_value(fb, inputs.body, inputs.src, id)
}

/// The single Cranelift value of a scalar-shaped projection, or an
/// [`CodegenError::Unsupported`] when the field is not scalar (a `String` field
/// is two words — its equality is a later slice).
fn single_value(values: &[Value], span: Span) -> Result<Value, CodegenError> {
    if let [value] = values {
        return Ok(*value);
    }
    Err(CodegenError::Unsupported(span))
}
