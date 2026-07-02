//! List construction + index-read lowering (slice P2.4).
//!
//! A bootstrap list is a **growable arena-backed interim** (`docs/impl/memory-model/arenas.md`):
//! the run path is resolve-only, so there is no static `N` to size a
//! `List<T, N>` slot yet. The element buffer is allocated in the actor arena via
//! `ck_rt_alloc` and reclaimed **wholesale** with the arena — no header, no GC,
//! no per-object free. Conceptually the list value is a small `(ptr, len, cap)`
//! header with `len = cap = count`; because a list literal is only ever the
//! inline receiver of an index-read this slice (it is never bound, passed, or
//! stored — `let` is R2), codegen materializes only the buffer pointer and the
//! statically-known `count`, deferring the full header to the bound-value /
//! collection-method slices. The static-N bounded slot lands with run-path
//! type-checking.
//!
//! - **Construction** `[a, b, c]` — the element **stride** is the element type's
//!   width (the same static-frame law as a record field: `Int` 8, `String` 16,
//!   variant 8, record = sum-of-fields), read manifestly from the elements;
//!   allocate `count * stride`, store each element at `i * stride`
//!   ([`emit_list_buffer`]).
//! - **Index-read** `xs[i]` — load the element at `buffer + i * stride`:
//!   [`emit_index_values`] loads a scalar / `String` element's word(s), and
//!   [`emit_index_addr`] returns a record element's base pointer so
//!   `xs[0].field` projects the indexed record's field. In-bounds only; a
//!   designed `Panic::raise(IndexOutOfBounds)` is R5.

use cranelift_codegen::ir::{InstBuilder, MemFlags, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_lower::floor_ir::{ExprId, ExprKind, ListMethod};
use ck_lower::layout::ValueRepr;

use super::concat::{emit_alloc, emit_memcpy};
use super::mock_layout::ElemKind;
use super::mock_state::{ListHeader, field_list_header, list_region_base};
use super::value::{
    emit_scalar_value, plan_fields, repr_types, store_value_at, value_repr, value_width,
    word_offset,
};
use super::{CodegenError, LocalSlots, UnitMainBody};

/// The element stride of a list literal in bytes — the element type's width
/// ([`value_width`]), read from the first element (all elements share a type, so
/// the first fixes the stride). An empty list has no elements and no stride.
fn element_stride(
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    elements: &[ExprId],
) -> Result<u32, CodegenError> {
    match elements.first() {
        Some(&first) => value_width(inputs, locals, first),
        None => Ok(0),
    }
}

/// The element representation of a list literal — the first element's
/// [`ValueRepr`] (`Int` / `String` / variant), driving the index-read load. A
/// record element has no scalar [`ValueRepr`]; it projects through
/// [`emit_index_addr`] instead, so this path is scalar / `String` only.
fn element_repr(
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    list_id: ExprId,
) -> Result<ValueRepr, CodegenError> {
    let node = inputs.body.expr(list_id);
    let ExprKind::List { elements } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let first = elements
        .first()
        .ok_or(CodegenError::Unsupported(node.span))?;
    value_repr(inputs, locals, *first)
}

/// Build a list literal's element buffer in the actor arena, returning
/// `(buffer_base, stride)`. Allocate `count * stride` via `ck_rt_alloc` (min 1
/// byte for an empty list — a valid, addressable slot), then store each element
/// at `i * stride` through the shared static-frame writer [`store_value_at`] (so
/// a record element lays out contiguously in place).
pub(super) fn emit_list_buffer(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    list_id: ExprId,
) -> Result<(Value, u32), CodegenError> {
    let node = inputs.body.expr(list_id);
    let ExprKind::List { elements } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let stride = element_stride(inputs, locals, elements)?;
    let count = u32::try_from(elements.len()).unwrap_or(u32::MAX);
    let total = stride.saturating_mul(count).max(1);
    let size = fb.ins().iconst(inputs.pointer, i64::from(total));
    let base = emit_alloc(fb, module, inputs.pointer, size)?;
    for (i, &element) in elements.iter().enumerate() {
        let index = u32::try_from(i).unwrap_or(u32::MAX);
        let offset = word_offset(index.saturating_mul(stride));
        store_value_at(fb, module, inputs, locals, element, base, offset)?;
    }
    Ok((base, stride))
}

/// The `(buffer_base, stride)` of an index-read receiver: an inline **list
/// literal** builds its buffer ([`emit_list_buffer`]); a mock-state region
/// **`List` field** (`s.items` in `s.items[i]`, E3) loads its buffer pointer
/// through the region handle, with the stride recorded at layout. Any other
/// receiver is outside this slice's index frame.
fn list_buffer_base(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    receiver: ExprId,
) -> Result<(Value, u32), CodegenError> {
    let node = inputs.body.expr(receiver);
    if let ExprKind::List { .. } = &node.kind {
        return emit_list_buffer(fb, module, inputs, locals, receiver);
    }
    if let ExprKind::FieldAccess {
        receiver: r,
        field_name,
    } = &node.kind
        && let Some((buffer, elem)) =
            super::mock_state::region_list_buffer(fb, module, inputs, *r, *field_name)
    {
        return Ok((buffer, elem.stride));
    }
    Err(CodegenError::Unsupported(node.span))
}

/// The element [`ValueRepr`] of an index-read receiver (the load type), mirroring
/// [`list_buffer_base`]: a list literal reads it off its first element; a region
/// `List` field reads the stride/repr recorded at layout. Pure lookup, no emit.
fn index_elem_repr(
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    receiver: ExprId,
) -> Result<ValueRepr, CodegenError> {
    let node = inputs.body.expr(receiver);
    if let ExprKind::List { .. } = &node.kind {
        return element_repr(inputs, locals, receiver);
    }
    if let ExprKind::FieldAccess {
        receiver: r,
        field_name,
    } = &node.kind
        && let Some(repr) = super::mock_state::region_list_elem_repr(inputs, *r, *field_name)
    {
        return Ok(repr);
    }
    Err(CodegenError::Unsupported(node.span))
}

/// The element address of an index-read `xs[i]`, returning `(elem_ptr, stride)`:
/// build the receiver list's buffer, then compute `buffer + i * stride`. The
/// index is a scalar `i64` ([`emit_scalar_value`]). Used both to load a scalar
/// element and as the base pointer of an indexed record element (`xs[0].field`).
pub(super) fn emit_index_addr(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    index_id: ExprId,
) -> Result<(Value, u32), CodegenError> {
    let node = inputs.body.expr(index_id);
    let ExprKind::Index { receiver, index } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let (base, stride) = list_buffer_base(fb, module, inputs, locals, *receiver)?;
    let idx = emit_scalar_value(fb, module, inputs, locals, *index)?;
    let stride_val = fb.ins().iconst(types::I64, i64::from(stride));
    let byte_offset = fb.ins().imul(idx, stride_val);
    let elem = fb.ins().iadd(base, byte_offset);
    Ok((elem, stride))
}

/// Project a field of a **record element read off a region list** (E5): the
/// `s.entries[0].message` / `.level` the greeter test asserts on. `access_id` is
/// the outer `FieldAccess`; its receiver must be an `Index` whose receiver is a
/// mock-state region `List` field of records (`FieldAccess { region-param,
/// list-field }`). Loads the field's buffer through the region handle, computes
/// the indexed element's base (`buffer + index * stride`), finds the named field
/// in the element's record layout, and loads its value words into `out` — a
/// `String` field the `(ptr, len)` pair, a variant field the one-`i64` tag. Any
/// other receiver shape (not an index into a region **record** list) returns
/// `false`, so the caller falls through to the inline-record path (P2.2).
pub(super) fn try_emit_region_record_field(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    access_id: ExprId,
    out: &mut Vec<Value>,
) -> Result<bool, CodegenError> {
    let node = inputs.body.expr(access_id);
    let ExprKind::FieldAccess {
        receiver: index_id,
        field_name,
    } = &node.kind
    else {
        return Ok(false);
    };
    let ExprKind::Index {
        receiver: list_recv,
        index,
    } = &inputs.body.expr(*index_id).kind
    else {
        return Ok(false);
    };
    let ExprKind::FieldAccess {
        receiver: region,
        field_name: list_field,
    } = &inputs.body.expr(*list_recv).kind
    else {
        return Ok(false);
    };
    let Some((buffer, elem)) =
        super::mock_state::region_list_buffer(fb, module, inputs, *region, *list_field)
    else {
        return Ok(false);
    };
    let ElemKind::Record(slots) = &elem.kind else {
        return Ok(false);
    };
    let slot = *slots
        .iter()
        .find(|s| s.name == *field_name)
        .ok_or(CodegenError::Unsupported(node.span))?;
    let elem_addr = element_address(fb, module, inputs, locals, buffer, elem.stride, *index)?;
    let mut offset = slot.offset;
    for ty in repr_types(slot.repr, inputs.pointer) {
        out.push(fb.ins().load(ty, MemFlags::trusted(), elem_addr, offset));
        offset += word_offset(ty.bytes());
    }
    Ok(true)
}

/// Project a field of a **record element read off an inline list literal**
/// (P2.4): the `xs[0].field` shape whose receiver list is constructed in
/// place. `access_id` is the outer `FieldAccess`; its receiver must be an
/// `Index` whose receiver is a list literal of record elements (every element
/// shares one layout, so the first fixes the offsets — planned via the shared
/// [`ck_lower::layout`] law, never re-derived). Returns `false` when the shape
/// does not match (the caller then rejects honestly); the region-list twin
/// ([`try_emit_region_record_field`]) is tried before this one.
pub(super) fn try_emit_list_record_field(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    access_id: ExprId,
    out: &mut Vec<Value>,
) -> Result<bool, CodegenError> {
    let node = inputs.body.expr(access_id);
    let ExprKind::FieldAccess {
        receiver: index_id,
        field_name,
    } = &node.kind
    else {
        return Ok(false);
    };
    let ExprKind::Index { receiver: list, .. } = &inputs.body.expr(*index_id).kind else {
        return Ok(false);
    };
    let ExprKind::List { elements } = &inputs.body.expr(*list).kind else {
        return Ok(false);
    };
    let Some(first) = elements.first() else {
        return Ok(false);
    };
    let ExprKind::Record { fields } = &inputs.body.expr(*first).kind else {
        return Ok(false);
    };
    let plan = plan_fields(inputs, locals, fields, node.span)?;
    let slot = *plan
        .field(*field_name)
        .ok_or(CodegenError::Unsupported(node.span))?;
    let (elem_addr, _stride) = emit_index_addr(fb, module, inputs, locals, *index_id)?;
    let mut offset = word_offset(slot.offset);
    for ty in repr_types(slot.repr, inputs.pointer) {
        out.push(fb.ins().load(ty, MemFlags::trusted(), elem_addr, offset));
        offset += word_offset(ty.bytes());
    }
    Ok(true)
}

/// The address of element `index` in a buffer of `stride`-byte elements:
/// `buffer + index * stride`. The index is a scalar `i64` ([`emit_scalar_value`]).
fn element_address(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    buffer: Value,
    stride: u32,
    index: ExprId,
) -> Result<Value, CodegenError> {
    let idx = emit_scalar_value(fb, module, inputs, locals, index)?;
    let stride_val = fb.ins().iconst(types::I64, i64::from(stride));
    let byte_offset = fb.ins().imul(idx, stride_val);
    Ok(fb.ins().iadd(buffer, byte_offset))
}

/// Lower a **list mutation** on a mock-state list field (E4): the `.append(e)` /
/// `.clear()` desugared into [`ExprKind::ListMutate`]. The receiver is a bare
/// sibling reference to the mock's owned `state { }` list field, mutated in
/// place through its `(ptr, len)` header (`super::mock_state`). Any other
/// receiver — or a receiver whose slot is not a list — is outside this frame.
pub(super) fn emit_list_mutate(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    mutate_id: ExprId,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(mutate_id);
    let ExprKind::ListMutate {
        receiver,
        method,
        args,
    } = &node.kind
    else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let header =
        field_list_header(inputs, *receiver).ok_or(CodegenError::Unsupported(node.span))?;
    match method {
        ListMethod::Append => {
            let arg = *args.first().ok_or(CodegenError::Unsupported(node.span))?;
            emit_append(fb, module, inputs, locals, &header, arg)
        }
        ListMethod::Clear => {
            emit_clear(fb, module, inputs.pointer, &header);
            Ok(())
        }
    }
}

/// Append one element to a mock-state list field's arena buffer (E4). Growth is
/// **copy-grow**: allocate a fresh `(len + 1) * stride` buffer, copy the existing
/// `len * stride` bytes (a `len == 0` copy is a safe no-op), store the new
/// element at index `len` through the shared static-frame writer
/// ([`store_value_at`], so the element stride is generic — an `Int` word or a
/// record's fields), then advance the header's `ptr` + `len`. No capacity is
/// reserved (the growable interim, not the bounded `List<T, N>` static slot —
/// shortcut C); the arena is reclaimed wholesale, so the old buffer is not freed.
fn emit_append(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    header: &ListHeader,
    arg: ExprId,
) -> Result<(), CodegenError> {
    let pointer = inputs.pointer;
    // The element stride is read from the appended value, not hard-coded (E5's
    // greeter appends a record element), so `.append` is stride-generic.
    let stride = value_width(inputs, locals, arg)?;
    let base = list_region_base(fb, module, pointer, header);
    let ptr = fb
        .ins()
        .load(pointer, MemFlags::trusted(), base, header.ptr_offset);
    let len = fb
        .ins()
        .load(pointer, MemFlags::trusted(), base, header.len_offset);

    let stride_val = fb.ins().iconst(pointer, i64::from(stride));
    let old_bytes = fb.ins().imul(len, stride_val);
    let one = fb.ins().iconst(pointer, 1);
    let new_len = fb.ins().iadd(len, one);
    let new_bytes = fb.ins().imul(new_len, stride_val);

    let new_buf = emit_alloc(fb, module, pointer, new_bytes)?;
    emit_memcpy(fb, module, pointer, (new_buf, ptr, old_bytes))?;
    let elem_addr = fb.ins().iadd(new_buf, old_bytes);
    store_value_at(fb, module, inputs, locals, arg, elem_addr, 0)?;

    fb.ins()
        .store(MemFlags::trusted(), new_buf, base, header.ptr_offset);
    fb.ins()
        .store(MemFlags::trusted(), new_len, base, header.len_offset);
    Ok(())
}

/// Empty a mock-state list field (E4): reset its header `len` to `0`. The buffer
/// pointer is left in place (a later `.append` copy-grows from `len == 0`,
/// reading no bytes), and the arena is reclaimed wholesale — no free.
fn emit_clear(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: cranelift_codegen::ir::Type,
    header: &ListHeader,
) {
    let base = list_region_base(fb, module, pointer, header);
    let zero = fb.ins().iconst(pointer, 0);
    fb.ins()
        .store(MemFlags::trusted(), zero, base, header.len_offset);
}

/// Load the value(s) of a scalar / `String` index-read `xs[i]` into `out`: an
/// `Int` / variant element is one `i64`, a `String` element the `(ptr, len)`
/// pair. The element repr comes from the receiver list's first element (manifest
/// typing — no inference). A record element is read as a base pointer through
/// [`emit_index_addr`] instead (field projection), so it never reaches here.
pub(super) fn emit_index_values(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    index_id: ExprId,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(index_id);
    let ExprKind::Index { receiver, .. } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let repr = index_elem_repr(inputs, locals, *receiver)?;
    let (elem, _stride) = emit_index_addr(fb, module, inputs, locals, index_id)?;
    let mut offset: u32 = 0;
    for ty in repr_types(repr, inputs.pointer) {
        out.push(
            fb.ins()
                .load(ty, MemFlags::trusted(), elem, word_offset(offset)),
        );
        offset += ty.bytes();
    }
    Ok(())
}
