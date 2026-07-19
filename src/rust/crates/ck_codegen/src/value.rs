//! The **value / memory-primitive emitter** — the mechanical Floor-value →
//! Cranelift walk every emit site shares, plus the LC3/LC4 memory primitives.
//!
//! This module replaced `record.rs` at LC3 and absorbed the argument
//! materializer when `concat.rs` died at LC4: record / list / String-`+`
//! construction is desugared **in the pass** (`ck_lower::lower`), so what
//! arrives here is primitive — [`ExprKind::FrameAlloc`] maps 1:1 to a
//! Cranelift stack slot, [`ExprKind::Alloc`] to the one alloc-leaf call
//! ([`super::leaf`]), [`ExprKind::Load`] / [`ExprKind::Store`] to
//! loads/stores at pass-computed offsets, [`ExprKind::Offset`] to
//! `base + index * stride`, [`ExprKind::StrValue`] to its two component
//! words. **No offset or width is derived here**: the layout law lives in
//! [`ck_lower::layout`] and the transitional mock paths import it
//! ([`value_repr`] / [`value_width`] are thin span-erroring wrappers over it).
//!
//! [`emit_arg`] is the flat value-list materializer every call site shares
//! (a `String` is its `(ptr, len)` pair, an `Int` one word);
//! [`emit_scalar_value`] the one-word value walk (the `Assert` operands,
//! branch conditions, `let` scalars, call leaves); [`store_value_at`] the
//! static-frame writer the transitional mock tier still stores records
//! through; [`emit_field_values`] the residual `FieldAccess` path —
//! mock-state region reads only, since every frame-record and list-element
//! projection now arrives as a `Load`.

use cranelift_codegen::ir::{
    InstBuilder, MemFlags, StackSlotData, StackSlotKind, Type, Value, types,
};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use std::sync::Arc;

use ck_hir::LocalId;
use ck_span::Span;
use ck_types::Ty;

use ck_lower::floor_ir::{self, ExprId, ExprKind, Resolution};
use ck_lower::layout::{self, ClifRepr, RecordLayout, RecordLayouts, ValueRepr};

use super::binding::{apply_scalar_convert, apply_scalar_op};
use super::strings::{emit_const, emit_scalar_const};
use super::{CodegenError, LocalSlots, UnitMainBody};

/// Log2 of a frame word's alignment: every value word (an `i64` or a pointer)
/// is 8-byte aligned, and `2^3 == 8`, so a contiguous layout is also aligned.
const FIELD_ALIGN_SHIFT: u8 = 3;

/// The Cranelift value types one [`ValueRepr`] loads/stores as, in order —
/// the *type* half of the representation (its widths/offsets live in
/// [`ck_lower::layout`], never re-derived here). An `Int` / bare variant is
/// one `i64`; a `String` the `(ptr, len)` pair; a `List` value one
/// buffer-pointer word.
pub(super) fn repr_types(repr: &ValueRepr, pointer: Type) -> Vec<Type> {
    match repr {
        ValueRepr::Int | ValueRepr::Variant => vec![types::I64],
        // Two pointer words: a `String`'s `(ptr, len)` pair, and (LC7) the
        // closure value's `(fn_ptr, env_ptr)` pair.
        ValueRepr::Str | ValueRepr::Closure => vec![pointer, pointer],
        ValueRepr::ListPtr => vec![pointer],
        // The pass-emitted byte-copy loop's transfer granularity (LC4).
        ValueRepr::Byte => vec![types::I8],
        // A sub-word scalar word (A3/A4b float + B2b narrow int) — the native
        // Cranelift type of the tag's machine repr (f8/f16 lower to f32, no
        // soft-float; a narrow int its genuine `I8`/`I16`/`I32`; [`clif_type`]).
        ValueRepr::Scalar(ty) => vec![clif_type(ClifRepr::of_leaf(*ty))],
        // FC-a: a record value type crosses as its fields' words in order, fully
        // flattened — each slot recursively contributes its own Cranelift types
        // (a scalar one, a `String` two, a nested record its flattened list).
        // Selection is on the layout's shape, never a type name.
        ValueRepr::Record(layout) => layout
            .fields
            .iter()
            .flat_map(|slot| repr_types(&slot.repr, pointer))
            .collect(),
    }
}

/// The shared value-type ABI layout of a type, or `None`: the flattened word
/// frame a POD crosses a `fn` boundary as — a record (FC-a) or a mixed-union
/// tagged-record frame (FC-b; `data` is sugar, so a union frame is a record).
/// A nominal reads its `TypeId`'s row (a record, or a narrowed single variant);
/// a `Ty::Union` any member variant's — every variant of a mixed union shares
/// one frame. Selection is by `TypeId`, never by name.
pub(super) fn abi_layout_of<'a>(
    ty: &Ty,
    layouts: &'a RecordLayouts,
) -> Option<&'a Arc<RecordLayout>> {
    match ty {
        Ty::Nominal { id, args } if args.is_empty() => layouts.get(id),
        Ty::Union(members) => members.iter().find_map(|m| abi_layout_of(m, layouts)),
        _ => None,
    }
}

/// The by-value crossing [`RecordLayout`] of a type — the tuple-aware boundary
/// resolver used at every record-ABI site (return / param / arg / call unpack /
/// record materialization). A record or mixed union reads its `TypeId`-keyed
/// [`RecordLayouts`] row exactly as before ([`abi_layout_of`]); a structural
/// [`Ty::Tuple`] — which has NO `TypeId` row — resolves by the same positional
/// frame law the pass uses ([`ck_lower::layout::value_repr_of_ty`], over the
/// body's settled snapshots), so a tuple crosses a `fn` boundary self-consistently
/// with its literal's frame. One law, two spellings; selection is on shape, never
/// a type name. `None` when the type is not a by-value POD frame.
pub(super) fn abi_layout_at(body: &floor_ir::Body, ty: &Ty) -> Option<Arc<RecordLayout>> {
    if let Some(layout) = abi_layout_of(ty, body.record_layouts()) {
        return Some(Arc::clone(layout));
    }
    match layout::value_repr_of_ty(body, ty)? {
        ValueRepr::Record(layout) => Some(layout),
        _ => None,
    }
}

/// The flattened `(offset, type)` return words of a **multi-word by-value
/// return** — the callee loads each off its result frame's base pointer to fill
/// the signature's return slots. A **record** (FC-a) is its `record_flat_words`
/// sequence; a **`String`** is its `(ptr, len)` pair — two pointer words at
/// offsets `0` and one word (the transitional `ValueRepr::Str` residue: a String
/// is a two-word value but not yet a `RecordLayout`, so it needs its own arm
/// here until the slice-8 `Ty::String` collapse folds it into the generic record
/// law). `None` for a single-word / `Unit` return (the caller uses `ValueWord`).
pub(super) fn ret_flat_words(
    body: &floor_ir::Body,
    ty: &Ty,
    pointer: Type,
) -> Option<Vec<(i32, Type)>> {
    if let Some(layout) = abi_layout_at(body, ty) {
        return Some(record_flat_words(&layout, pointer));
    }
    match layout::value_repr_of_ty(body, ty)? {
        ValueRepr::Str => Some(vec![(0, pointer), (pointer.bytes().cast_signed(), pointer)]),
        _ => None,
    }
}

/// The flattened `(byte offset, Cranelift type)` list of a record's crossing
/// words — in the exact order [`repr_types`] produces the types, so a record's
/// caller-side flatten, callee-side repack, and record return all store/load
/// the same word at the same frame offset. A nested record slot recurses (its
/// words sit at the parent offset + the nested offset); every other slot lays
/// its `repr_types` words consecutively from the slot's offset.
pub(super) fn record_flat_words(layout: &RecordLayout, pointer: Type) -> Vec<(i32, Type)> {
    let mut out = Vec::new();
    flatten_record_words(layout, 0, pointer, &mut out);
    out
}

fn flatten_record_words(
    layout: &RecordLayout,
    base: u32,
    pointer: Type,
    out: &mut Vec<(i32, Type)>,
) {
    for slot in &layout.fields {
        match &slot.repr {
            ValueRepr::Record(inner) => {
                flatten_record_words(inner, base + slot.offset, pointer, out);
            }
            other => {
                let mut off = base + slot.offset;
                for ty in repr_types(other, pointer) {
                    out.push((word_offset(off), ty));
                    off += ty.bytes();
                }
            }
        }
    }
}

/// The one Cranelift value type a [`ClifRepr`] names — the mechanical final leg
/// of the CkLang-scalar → machine mapping (whose decisions all live on
/// the leaf repr via [`ClifRepr::of_leaf`], never re-derived here). Codegen adds nothing:
/// each abstract repr is exactly one `types::*`.
pub(super) fn clif_type(repr: ClifRepr) -> Type {
    match repr {
        ClifRepr::I8 => types::I8,
        ClifRepr::I16 => types::I16,
        ClifRepr::I32 => types::I32,
        ClifRepr::I64 => types::I64,
        ClifRepr::F32 => types::F32,
        ClifRepr::F64 => types::F64,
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
        // A resolved reference: a bare-variant tag (P2.3) or a one-word local.
        ExprKind::Ref(res) => emit_scalar_ref(fb, inputs, locals, *res, node.span),
        // The generic primitive scalar tier (LC2/A3): ONE node, ONE mechanical
        // translator — the `LeafRepr` tag drives int vs float ([`apply_scalar_op`]).
        ExprKind::ScalarOp { op, ty, a, b } => {
            let l = emit_scalar_value(fb, module, inputs, locals, *a)?;
            let r = emit_scalar_value(fb, module, inputs, locals, *b)?;
            Ok(apply_scalar_op(fb, *op, *ty, (l, r)))
        }
        // A scalar repr conversion (A4): the single mechanical `(from, to)` op.
        ExprKind::ScalarConvert { from, to, value } => {
            let v = emit_scalar_value(fb, module, inputs, locals, *value)?;
            Ok(apply_scalar_convert(fb, *from, *to, v))
        }
        // A call in value position (FS4): a machine-op / syscall leaf or a
        // value-returning user fn — one scalar word.
        ExprKind::Call { .. } => super::call::emit_call_value(fb, module, inputs, locals, id),
        // The LC3/LC4 memory primitives — mechanical.
        ExprKind::FrameAlloc { size } => Ok(emit_frame_addr(fb, inputs.pointer, *size)),
        // The pass's arena-allocation decision (LC4): exactly the one
        // alloc-leaf call codegen has always emitted, nothing composed here.
        ExprKind::Alloc { size } => {
            let n = emit_scalar_value(fb, module, inputs, locals, *size)?;
            super::leaf::emit_alloc(fb, module, inputs.pointer, inputs.alloc_target, n)
        }
        ExprKind::Offset { .. } => emit_offset_value(fb, module, inputs, locals, id),
        // A program-global cell's base address (LC10 raise / FS5-Arena /
        // FS-test) — one generic word; the node carries `(symbol, size)`.
        ExprKind::CellBase { symbol, size } => {
            super::cell::cell_addr(fb, module, inputs.pointer, symbol, *size)
        }
        // A record value materializes its frame base; every other read is one
        // word (mock regions / list elements) — see [`super::record_value`].
        ExprKind::Record { .. }
        | ExprKind::Load { .. }
        | ExprKind::FieldAccess { .. }
        | ExprKind::Index { .. } => {
            super::record_value::emit_read_or_record(fb, module, inputs, locals, id)
        }
        // The indirect-call tier (LC7) — mechanical (`super::indirect`).
        ExprKind::FuncAddr { .. } => super::indirect::emit_func_addr(fb, module, inputs, id),
        ExprKind::CallIndirect { .. } => {
            super::indirect::emit_call_indirect_value(fb, module, inputs, locals, id)
        }
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}

/// Emit a scalar `Ref`'s one word: a bare-variant reference (`Color::Red`)
/// is its integer tag (P2.3); a local reference reads its single bound word
/// (a multi-word local in scalar position is an honest error). Split from
/// [`emit_scalar_value`] to keep it under the R4 per-function line cap.
fn emit_scalar_ref(
    fb: &mut FunctionBuilder,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    res: Resolution,
    span: Span,
) -> Result<Value, CodegenError> {
    match res {
        Resolution::Variant(type_id) => {
            let tag = inputs
                .variants
                .lookup(type_id)
                .ok_or(CodegenError::Unsupported(span))?;
            Ok(fb.ins().iconst(types::I64, tag))
        }
        Resolution::Local(local_id) => match locals.get(&local_id).map(Vec::as_slice) {
            Some([value]) => Ok(*value),
            _ => Err(CodegenError::Unsupported(span)),
        },
        _ => Err(CodegenError::Unsupported(span)),
    }
}

/// Emit a one-word read — a memory-primitive `Load` (LC3/LC4) or a residual
/// mock-region `FieldAccess` / `Index` — requiring exactly one value word (a
/// two-word `String` read in scalar position is an honest error).
pub(super) fn emit_single_read(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
) -> Result<Value, CodegenError> {
    let node = inputs.body.expr(id);
    let mut values = Vec::new();
    match &node.kind {
        ExprKind::Load { .. } => emit_load_words(fb, module, inputs, locals, id, &mut values)?,
        ExprKind::FieldAccess { .. } => {
            super::record_value::emit_field_values(fb, module, inputs, locals, id, &mut values)?;
        }
        _ => super::list::emit_index_values(fb, module, inputs, locals, id, &mut values)?,
    }
    single_value(&values, node.span)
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
pub(super) fn emit_frame_addr(fb: &mut FunctionBuilder, pointer: Type, size: u32) -> Value {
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
    for ty in repr_types(repr, inputs.pointer) {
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
/// half of the static frame layout, retained for the **mock residue** only
/// since LC4 (the region init and `.append`: run-path stores arrive as
/// pass-emitted `Store` primitives). A transitional **record** literal (a
/// mock `.append` argument) stores its fields at their planned sub-offsets
/// (layout imported from the pass — [`plan_fields`]); a **list** (a mock
/// `state { }` initializer root) stores its single buffer-pointer word; every
/// other value materializes its word list via [`emit_arg`] and stores
/// consecutively.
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
    // A record-typed value that is NOT a literal (a record-returning call, a
    // record-typed projection) copies its flattened words inline (the FC-a ABI
    // flattening), never a base pointer ([`super::record_value`]).
    if super::record_value::store_record_flat(fb, module, inputs, locals, id, base, base_offset)? {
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

/// Lower one call argument into the flat Cranelift value list the callee is
/// invoked with. A `String` constant expands to the pair `(ptr, len)`; an `Int`
/// to one `i64`; a **reference to a body-local** (a parameter) pushes that
/// local's already-bound value list verbatim; a desugared concat result
/// ([`ExprKind::StrValue`], LC4) pushes its two component words. Other
/// argument forms are outside this frame.
pub(crate) fn emit_arg(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    id: ExprId,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(id);
    match &node.kind {
        // A folded constant (LC2): an `Int` one word, a `String` its
        // `(ptr, len)` pair — the value is on the node, never span-read.
        ExprKind::Const(c) => emit_const(fb, module, c, inputs.pointer, out),
        // A scalar op / repr conversion — one word, through the shared scalar
        // frame exactly as in value position.
        ExprKind::ScalarOp { .. } | ExprKind::ScalarConvert { .. } => {
            let value = emit_scalar_value(fb, module, inputs, locals, id)?;
            out.push(value);
            Ok(())
        }
        ExprKind::Ref(Resolution::Local(local_id)) => {
            emit_local_arg(fb, module, inputs, locals, *local_id, node.span, out)
        }
        // A bare-variant reference (`Color::Green`) is its integer tag — one
        // `i64` word (P2.3), embedding into an effect op exactly like an `Int`.
        ExprKind::Ref(Resolution::Variant(type_id)) => {
            let tag = inputs
                .variants
                .lookup(*type_id)
                .ok_or(CodegenError::Unsupported(node.span))?;
            out.push(fb.ins().iconst(types::I64, tag));
            Ok(())
        }
        // A desugared String value (LC4): its two already-computed component
        // words — the `(ptr, len)` shape, assembled mechanically.
        ExprKind::StrValue { ptr, len } => {
            out.push(emit_scalar_value(fb, module, inputs, locals, *ptr)?);
            out.push(emit_scalar_value(fb, module, inputs, locals, *len)?);
            Ok(())
        }
        // A field projection (a mock-region read, or an L1 record-typed
        // receiver) pushes its value word(s) straight onto the argument list.
        ExprKind::FieldAccess { .. } => {
            super::record_value::emit_field_values(fb, module, inputs, locals, id, out)
        }
        // A desugared frame-field / list-element read (LC3/LC4): its
        // pass-computed word(s) push straight onto the argument list.
        ExprKind::Load { .. } => emit_load_words(fb, module, inputs, locals, id, out),
        // A transitional index-read off a mock-region list (E3/E4): its
        // element value(s) push straight onto the argument list.
        ExprKind::Index { .. } => {
            super::list::emit_index_values(fb, module, inputs, locals, id, out)
        }
        // An intrinsic-leaf / value-returning-user call in argument position
        // (FS4): `Floor::mmap(64)` as the base address, `handle_at` /
        // `load` nested in another call. Each yields one scalar word. NOT extended
        // to general call nesting — only the leaves + a value-returning user fn.
        ExprKind::Call { .. } => {
            let value = super::call::emit_call_value(fb, module, inputs, locals, id)?;
            out.push(value);
            Ok(())
        }
        // A function pointer in argument position (LC7/`FS7a`): one word — the
        // freestanding actor entry passes the hoisted behavior's address to
        // `Supervisor::run` as its opaque handle parameter.
        ExprKind::FuncAddr { .. } => {
            out.push(super::indirect::emit_func_addr(fb, module, inputs, id)?);
            Ok(())
        }
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}

/// Push a `Ref`-to-local argument's value words onto `out`. A bare sibling
/// reference to a mock-state field inside a mock op body (`count`, E3) reads
/// through the region's global base-pointer handle; otherwise the local's bound
/// value list (a `String`'s `(ptr, len)`, an `Int`'s one word) is pushed verbatim.
fn emit_local_arg(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    local_id: LocalId,
    span: Span,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    if super::mock_state::try_emit_field_ref(fb, module, inputs, local_id, out) {
        return Ok(());
    }
    let values = locals
        .get(&local_id)
        .ok_or(CodegenError::Unsupported(span))?;
    out.extend_from_slice(values);
    Ok(())
}
