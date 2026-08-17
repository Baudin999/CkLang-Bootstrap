//! The **record value materializer** (L1) — the recursive emitter that lowers a
//! record value in value / arg / store position, split out of [`super::value`]
//! to hold that file under its R3 cap.
//!
//! A record is a fixed frame (`ck_lower::layout`): a record LOCAL / param is a
//! one-word base pointer to its frame; a record VALUE crosses a boundary / lays
//! out inside another frame as its fully flattened word sequence (FC-a). This
//! module bridges the two — materialize any record-typed Floor node to a base
//! pointer ([`emit_record_value`]), copy a record's flattened words into a
//! parent frame ([`store_record_flat`]), and project a scalar / `String` field
//! off a record-typed receiver ([`emit_record_field`]). Selection is on the
//! value's shape / recorded-type layout, never a type name.

use cranelift_codegen::ir::{InstBuilder, MemFlagsData, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use std::sync::Arc;

use ck_hir::Symbol;

use ck_lower::floor_ir::{ExprId, ExprKind, Resolution};
use ck_lower::layout::{FieldSlot, RecordLayout};

use super::arg::store_value_at;
use super::value::{
    abi_layout_at, emit_frame_addr, emit_scalar_value, emit_single_read, plan_fields,
    record_flat_words, repr_types, word_offset,
};
use super::{CodegenError, LocalSlots, UnitMainBody};

/// The shared value-type ABI [`RecordLayout`] of `id`'s recorded type, or
/// `None` when `id` is not a record/union value — the codegen twin of the
/// pass's [`ck_lower::layout::value_repr`] record classification, keyed by
/// `TypeId` off the settled snapshots, never a name.
pub(super) fn record_layout_at(inputs: &UnitMainBody<'_>, id: ExprId) -> Option<Arc<RecordLayout>> {
    let ty = inputs.body.type_of(id)?;
    abi_layout_at(inputs.body, ty)
}

/// A base pointer advanced by `offset` bytes — the in-place address of a nested
/// record within its parent frame (offset `0` is the base itself, no add).
fn offset_ptr(fb: &mut FunctionBuilder, base: Value, offset: u32) -> Value {
    if offset == 0 {
        return base;
    }
    let ptr_ty = fb.func.dfg.value_type(base);
    let delta = fb.ins().iconst(ptr_ty, i64::from(word_offset(offset)));
    fb.ins().iadd(base, delta)
}

/// Emit a `Record` / `Load` / `FieldAccess` / `Index` node in scalar
/// (base-word) position: a record-typed node (a record literal, a record-typed
/// projection) materializes its frame base ([`emit_record_value`]); every other
/// shape is the one-word read ([`emit_single_read`]).
pub(super) fn emit_read_or_record(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let is_record_literal = matches!(inputs.body.expr(id).kind, ExprKind::Record { .. });
    if is_record_literal || record_layout_at(inputs, id).is_some() {
        emit_record_value(fb, module, inputs, locals, id)
    } else {
        emit_single_read(fb, module, inputs, locals, id)
    }
}

/// Materialize a **record value** as a base pointer to its flattened frame —
/// the one recursive emitter every value / arg position shares (the "emit
/// sub-expressions before consuming" law). A **record literal** allocates a
/// fresh frame and stores its fields (each sub-expression emitted first,
/// recursively); a record-returning **call** yields the frame its result was
/// already repacked into ([`super::user_fn::emit_user_call_value`]); a
/// record-typed **projection** (`Load` / `FieldAccess`) yields the in-place
/// sub-address of the nested record — no copy, since an immutable POD lives
/// inline in its parent frame; a record-bound **local** / param holds its base
/// pointer directly. Selection is on the value shape, never a type name.
pub(super) fn emit_record_value(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let node = inputs.body.expr(id);
    match &node.kind {
        // A transitional record literal → a fresh frame, its fields stored in
        // place (the sub-expressions are emitted by [`store_value_at`] first).
        ExprKind::Record { fields } => {
            let plan = plan_fields(inputs, locals, fields, node.span)?;
            let base = emit_frame_addr(fb, inputs.pointer, plan.size);
            store_value_at(fb, module, inputs, locals, id, base, 0)?;
            Ok(base)
        }
        // A record-returning call already repacks its flattened result into a
        // fresh caller frame; its single "word" IS that frame's base pointer.
        ExprKind::Call { .. } => super::call::emit_call_value(fb, module, inputs, locals, id),
        // A record-typed field projection off a record: the nested record's
        // words live inline at `base(receiver) + field offset` — yield that
        // sub-address (`Load` carries the offset on the node; `FieldAccess`
        // reads it from the receiver's layout).
        ExprKind::Load { addr, offset, .. } => {
            let base = emit_scalar_value(fb, module, inputs, locals, *addr)?;
            Ok(offset_ptr(fb, base, *offset))
        }
        ExprKind::FieldAccess {
            receiver,
            field_name,
        } => {
            let (base, slot) =
                record_field_slot(fb, module, inputs, locals, *receiver, *field_name)?;
            Ok(offset_ptr(fb, base, slot.offset))
        }
        // A record-bound local / param holds its frame base pointer as its one
        // bound word (repacked at [`super::user_fn::bind_params`] / a `let`);
        // a record-typed fresh frame (the raise propagation's dummy return —
        // its words are never read) IS its base the same way. So is a strided
        // list ELEMENT (LC4): the `Offset` node is already the address of a
        // frame laid out in place inside the buffer, which is the same no-copy
        // sub-address the `Load` arm above yields for a nested field.
        ExprKind::Ref(Resolution::Local(_))
        | ExprKind::FrameAlloc { .. }
        | ExprKind::Offset { .. } => emit_scalar_value(fb, module, inputs, locals, id),
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}

/// Copy a record-typed value's flattened words into a parent frame at
/// `base_offset` — the store half of the record law: read the source record's
/// base ([`emit_record_value`]) and store each flat word at its planned
/// sub-offset, so a nested record lays out inline (consistent with the FC-a ABI
/// flattening), never a base pointer. Returns `false` when `id` is not a
/// record-typed value, so the caller falls through to its scalar store.
pub(super) fn store_record_flat(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
    base: Value,
    base_offset: i32,
) -> Result<bool, CodegenError> {
    let Some(layout) = record_layout_at(inputs, id) else {
        return Ok(false);
    };
    let src = emit_record_value(fb, module, inputs, locals, id)?;
    for (off, wty) in record_flat_words(&layout, inputs.pointer) {
        let word = fb.ins().load(wty, MemFlagsData::trusted(), src, off);
        fb.ins()
            .store(MemFlagsData::trusted(), word, base, base_offset + off);
    }
    Ok(true)
}

/// Project a **transitional** `FieldAccess`, appending its value word(s) to
/// `out`. Since LC3/LC4 every frame-record and list-literal-element projection
/// desugars to a `Load` in the pass, so the receivers that remain are the
/// codegen-owned mock ones — a mock-state region field (`s.count`, E3) and a
/// record element of a region list (`s.entries[0].message`, E5) — plus the L1
/// record-typed receiver (`mk().x`, a chain's `o.inner.v`). Anything else is an
/// honest error.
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
    // A type's attribute read (`u64.size`, `plan_sizes.md` §1.3): the driver
    // folded it to a number, so bake the `iconst` and emit no read — a
    // compile-time attribute has no runtime receiver to project off. The single
    // funnel every `FieldAccess` read reaches (scalar position via
    // `emit_single_read`, argument position via `super::arg`), so one check
    // covers both.
    if let Some(value) = inputs.mem_types.const_fold_at(node.span, inputs.active_fn) {
        out.push(fb.ins().iconst(types::I64, value));
        return Ok(());
    }
    if super::mock_state::try_emit_region_field(fb, module, inputs, *receiver, *field_name, out)? {
        return Ok(());
    }
    if super::list::try_emit_region_record_field(fb, module, inputs, locals, access_id, out)? {
        return Ok(());
    }
    if emit_record_field(fb, module, inputs, locals, *receiver, *field_name, out)? {
        return Ok(());
    }
    Err(CodegenError::Unsupported(node.span))
}

/// Project a scalar / `String` field off a **record-typed receiver** (`mk().x`,
/// the tail of a chain `o.inner.v`): materialize the receiver's base and load
/// the field's word(s) at its planned offset into `out`. A record-typed field
/// never reaches here — it is intercepted as a sub-base in [`emit_record_value`]
/// before this read path. Returns `false` when the receiver is not record-typed,
/// so the caller falls through to its honest error.
pub(super) fn emit_record_field(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    receiver: ExprId,
    field_name: Symbol,
    out: &mut Vec<Value>,
) -> Result<bool, CodegenError> {
    if record_layout_at(inputs, receiver).is_none() {
        return Ok(false);
    }
    let (base, slot) = record_field_slot(fb, module, inputs, locals, receiver, field_name)?;
    let mut off = word_offset(slot.offset);
    for ty in repr_types(&slot.repr, inputs.pointer) {
        out.push(fb.ins().load(ty, MemFlagsData::trusted(), base, off));
        off += word_offset(ty.bytes());
    }
    Ok(true)
}

/// The `(receiver base pointer, field slot)` of a projection off a record-typed
/// receiver: look the field up in the receiver's shared [`RecordLayout`] and
/// materialize the receiver's base ([`emit_record_value`]).
fn record_field_slot(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    receiver: ExprId,
    field_name: Symbol,
) -> Result<(Value, FieldSlot), CodegenError> {
    let span = inputs.body.expr(receiver).span;
    let layout = record_layout_at(inputs, receiver).ok_or(CodegenError::Unsupported(span))?;
    let slot = layout
        .field(field_name)
        .cloned()
        .ok_or(CodegenError::Unsupported(span))?;
    let base = emit_record_value(fb, module, inputs, locals, receiver)?;
    Ok((base, slot))
}
