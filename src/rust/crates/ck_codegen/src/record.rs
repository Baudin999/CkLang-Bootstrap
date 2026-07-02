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

use ck_lower::floor_ir::{BinOp, ConstVal, ExprId, ExprKind, FieldInit, Resolution, UnOp};

use super::binding::{apply_int_binop, apply_scalar_op};
use super::concat::emit_arg;
use super::strings::emit_scalar_const;
use super::{CodegenError, LocalSlots, UnitMainBody};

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
pub(super) enum FieldRepr {
    Int,
    Str,
    /// A bare-variant field (`level: Color`): its discriminant **tag**, one
    /// `i64` word (P2.3) — the max-of-cases layout collapsing to a tag when
    /// every case is empty (`docs/impl/memory-model/arenas.md`).
    Variant,
    /// A `List` field (`items: List<Int>`): a single **buffer pointer** word
    /// (E3). The element buffer itself is arena-allocated (`super::list`); the
    /// field stores only the pointer to it, so a record / mock-state region field
    /// stays fixed-size and an `xs[i]` read reaches the buffer through the word.
    ListPtr,
}

impl FieldRepr {
    /// The Cranelift value types this field stores / loads as, in order. Their
    /// byte widths sum to the field's size, so the layout advances by iterating
    /// them (no separate size table). An `Int` and a bare `Variant` are each one
    /// `i64`; a `String` is the `(ptr, len)` pair; a `List` field is one pointer
    /// word (its buffer pointer).
    pub(super) fn value_types(self, pointer: Type) -> Vec<Type> {
        match self {
            Self::Int | Self::Variant => vec![types::I64],
            Self::Str => vec![pointer, pointer],
            Self::ListPtr => vec![pointer],
        }
    }
}

/// One planned field slot: its name (to match a projection), its value
/// expression (to evaluate at construction), its byte offset within the record
/// frame, and its representation. Shared with the sibling destructure path
/// ([`super::binding`], R2c), which reads a plan's `name`/`offset`/`repr` to
/// project a field into a `let` binder's local.
pub(super) struct FieldPlan {
    pub(super) name: Symbol,
    value: ExprId,
    pub(super) offset: i32,
    pub(super) repr: FieldRepr,
}

/// Read a field value's runtime representation from its Floor IR form — the same
/// value frame `emit_arg` lowers. An `Int` literal is one `i64`; a `String`
/// literal or `String` concatenation (`+` in value position, per `emit_arg`) is
/// the pair; a reference to a local takes the local's word count. Any other form
/// is outside this slice's field frame.
pub(super) fn value_repr(
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<FieldRepr, CodegenError> {
    let node = inputs.body.expr(id);
    if let ExprKind::Const(ConstVal::Int(_)) = &node.kind {
        return Ok(FieldRepr::Int);
    }
    if let ExprKind::Const(ConstVal::Str(_)) = &node.kind {
        return Ok(FieldRepr::Str);
    }
    // A primitive scalar op (LC2) is one `i64` word; a transitional `+`
    // (`BinaryOp` survives lowering only as the String-concat / untyped
    // candidate) is the `(ptr, len)` pair, as before.
    if let ExprKind::IntOp { .. } = &node.kind {
        return Ok(FieldRepr::Int);
    }
    if let ExprKind::BinaryOp { op: BinOp::Add, .. } = &node.kind {
        return Ok(FieldRepr::Str);
    }
    if let ExprKind::Ref(Resolution::Variant(_)) = &node.kind {
        return Ok(FieldRepr::Variant);
    }
    // A `List` field / element stores a single buffer-pointer word (E3): the
    // element buffer is arena-allocated separately (`super::list`).
    if let ExprKind::List { .. } = &node.kind {
        return Ok(FieldRepr::ListPtr);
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
/// also aligned). Returns the plan and the total size in bytes. `pub(super)` so
/// the destructure path ([`super::binding`], R2c) re-derives the same layout to
/// project a field into a `let` binder.
pub(super) fn plan_fields(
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
pub(super) fn word_offset(cursor: u32) -> i32 {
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
    store_fields_at(fb, module, inputs, locals, &plan, base, 0)?;
    Ok(base)
}

/// Store one value's word(s) into a base pointer at `base_offset` — the write
/// half of the static frame layout, shared by record construction and list
/// element storage (P2.4). A **record** value stores its own fields at their
/// sub-offsets (nested contiguous layout); every other value form materializes
/// its Cranelift word list via [`emit_arg`] and stores them consecutively (an
/// `Int` one `i64`, a `String` the `(ptr, len)` pair, a variant its tag word).
/// The destination is reached only through `(base, base_offset)`, so the same
/// code writes a stack slot, an arena record, or an arena list element buffer.
pub(super) fn store_value_at(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
    base: Value,
    base_offset: i32,
) -> Result<(), CodegenError> {
    if let ExprKind::Record { fields } = &inputs.body.expr(id).kind {
        let (plan, _size) = plan_fields(inputs, locals, fields, inputs.pointer)?;
        return store_fields_at(fb, module, inputs, locals, &plan, base, base_offset);
    }
    // A `List` value stores a single buffer-pointer word (E3): build the element
    // buffer in the arena, then store its base pointer at the slot. The list's
    // own elements lay out inside that buffer, not inline in this frame.
    if let ExprKind::List { .. } = &inputs.body.expr(id).kind {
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

/// Store every field of a planned record into `base` at `base_offset + f.offset`
/// (each field recursing through [`store_value_at`], so a nested record lays out
/// contiguously). Shared by [`emit_record_addr`] and [`store_value_at`]'s record
/// arm.
fn store_fields_at(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    plan: &[FieldPlan],
    base: Value,
    base_offset: i32,
) -> Result<(), CodegenError> {
    for field in plan {
        store_value_at(
            fb,
            module,
            inputs,
            locals,
            field.value,
            base,
            base_offset + field.offset,
        )?;
    }
    Ok(())
}

/// The byte width of one value in the static frame layout — a record is the sum
/// of its fields (via [`plan_fields`]), every other form the sum of its
/// representation's word widths (`Int` 8, `String` 16, variant 8). This is the
/// list **element stride** (P2.4) and the record field size, one law.
pub(super) fn value_width(
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<u32, CodegenError> {
    if let ExprKind::Record { fields } = &inputs.body.expr(id).kind {
        let (_plan, size) = plan_fields(inputs, locals, fields, inputs.pointer)?;
        return Ok(size);
    }
    let repr = value_repr(inputs, locals, id)?;
    Ok(repr
        .value_types(inputs.pointer)
        .iter()
        .map(|ty| ty.bytes())
        .sum())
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
    // A projection off a mock-state region param (`s.count`, E3): read the field
    // through the region's global base-pointer handle, not an inline record.
    if super::mock_state::try_emit_region_field(fb, module, inputs, *receiver, *field_name, out)? {
        return Ok(());
    }
    // A field of a **record element read off a region list** (`s.entries[0].message`,
    // E5): the receiver is an index-read into a region `List` field of records.
    if super::list::try_emit_region_record_field(fb, module, inputs, locals, access_id, out)? {
        return Ok(());
    }
    let base = emit_receiver_addr(fb, module, inputs, locals, *receiver)?;
    let fields = receiver_record_fields(inputs, *receiver)?;
    let (plan, _size) = plan_fields(inputs, locals, fields, inputs.pointer)?;
    project_field(fb, inputs.pointer, &plan, *field_name, base, node.span, out)
}

/// Load one field's word(s) from a record's frame at `base`, appending them to
/// `out` — the reusable field-projection primitive (R2c). Find the named field in
/// `plan` (the record's [`plan_fields`] layout), then load its representation's
/// words at the field's byte offset: an `Int`/variant one `i64`, a `String` the
/// `(ptr, len)` pair. Shared by [`emit_field_values`] (a `r.field` value-position
/// read) and the destructure path ([`super::binding::emit_let`], projecting each
/// field into a `let` binder's local); R2d reuses it to bind a matched variant's
/// payload fields. A name absent from the layout is [`CodegenError::Unsupported`]
/// at `span` — never a guessed offset.
pub(super) fn project_field(
    fb: &mut FunctionBuilder,
    pointer: Type,
    plan: &[FieldPlan],
    field_name: Symbol,
    base: Value,
    span: Span,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    let field = plan
        .iter()
        .find(|f| f.name == field_name)
        .ok_or(CodegenError::Unsupported(span))?;
    let mut offset = field.offset;
    for ty in field.repr.value_types(pointer) {
        out.push(fb.ins().load(ty, MemFlags::trusted(), base, offset));
        offset += word_offset(ty.bytes());
    }
    Ok(())
}

/// The base pointer of a field-projection receiver's record frame. A **record**
/// construction places its frame and returns its base ([`emit_record_addr`]); an
/// **index-read into a list of records** returns the indexed element's base
/// pointer (P2.4 — so `xs[0].field` projects the field of the indexed element).
/// Any other receiver is outside this slice's frame (`let`-bound receivers are
/// R2).
fn emit_receiver_addr(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    receiver: ExprId,
) -> Result<Value, CodegenError> {
    let node = inputs.body.expr(receiver);
    if let ExprKind::Record { .. } = &node.kind {
        return emit_record_addr(fb, module, inputs, locals, receiver);
    }
    if let ExprKind::Index { .. } = &node.kind {
        return super::list::emit_index_addr(fb, module, inputs, locals, receiver)
            .map(|(base, _stride)| base);
    }
    Err(CodegenError::Unsupported(node.span))
}

/// The record fields that describe a field-projection receiver's layout: a
/// record construction's own fields, or — for an index-read into a list of
/// records — the list's first element's fields (every element shares one layout,
/// so the first fixes the offsets). Borrows the body arena for the returned
/// slice's lifetime.
fn receiver_record_fields<'a>(
    inputs: &UnitMainBody<'a>,
    receiver: ExprId,
) -> Result<&'a [FieldInit], CodegenError> {
    let node = inputs.body.expr(receiver);
    if let ExprKind::Record { fields } = &node.kind {
        return Ok(fields);
    }
    // An index-read into a list of records: every element shares one layout, so
    // the list's first element's fields fix the offsets.
    let ExprKind::Index { receiver: list, .. } = &node.kind else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let list_node = inputs.body.expr(*list);
    let ExprKind::List { elements } = &list_node.kind else {
        return Err(CodegenError::Unsupported(list_node.span));
    };
    let first = elements
        .first()
        .ok_or(CodegenError::Unsupported(list_node.span))?;
    let elem_node = inputs.body.expr(*first);
    let ExprKind::Record { fields } = &elem_node.kind else {
        return Err(CodegenError::Unsupported(elem_node.span));
    };
    Ok(fields)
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
    // An index-read `xs[i]` of a scalar element (`Int` / variant) is one `i64`,
    // so it is a scalar `Assert::equal` operand (P2.4). A `String`-element read
    // is two words — not a scalar operand this slice (`String ==` is P2.5).
    if let ExprKind::Index { .. } = &node.kind {
        let mut values = Vec::new();
        super::list::emit_index_values(fb, module, inputs, locals, id, &mut values)?;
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
    // A folded constant (LC2): an `Int` / `Bool` immediate is one word (a
    // `String` constant is two — not a scalar).
    if let ExprKind::Const(c) = &node.kind {
        return emit_scalar_const(fb, c, node.span);
    }
    // The primitive scalar tier (LC2): recurse through THIS locals-aware emit
    // so `a + 22` reads the bound `a`, then apply the 1:1 Cranelift op.
    if let ExprKind::IntOp { op, a, b } = &node.kind {
        let l = emit_scalar_value(fb, module, inputs, locals, *a)?;
        let r = emit_scalar_value(fb, module, inputs, locals, *b)?;
        return Ok(apply_scalar_op(fb, *op, (l, r)));
    }
    // The transitional `BinaryOp` (an untyped body's operator — the mock
    // sliver): still shape-dispatched here as integer arithmetic when it lands
    // in scalar position, exactly as before LC2.
    if let ExprKind::BinaryOp { op, lhs, rhs } = &node.kind {
        let l = emit_scalar_value(fb, module, inputs, locals, *lhs)?;
        let r = emit_scalar_value(fb, module, inputs, locals, *rhs)?;
        return apply_int_binop(fb, *op, (l, r), node.span);
    }
    if let ExprKind::UnaryOp {
        op: UnOp::Neg,
        operand,
    } = &node.kind
    {
        let v = emit_scalar_value(fb, module, inputs, locals, *operand)?;
        return Ok(fb.ins().ineg(v));
    }
    // A call in value position (FS4): a `Memory` machine-op leaf (`handle_at` →
    // `iadd`, `load`, `size_of`), a syscall value (`os_acquire` → `mmap`), or a
    // value-returning user fn (`roundtrip`). All yield one scalar word here.
    if let ExprKind::Call { .. } = &node.kind {
        return super::call::emit_call_value(fb, module, inputs, locals, id);
    }
    Err(CodegenError::Unsupported(node.span))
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
