//! The **argument / value-list materializer** — the flat Cranelift value-list
//! every call site shares, plus the static-frame writer the transitional mock
//! tier stores records through. Split out of [`super::value`] to hold that file
//! under its R3 per-crate line cap; the emit walk it composes with
//! ([`emit_scalar_value`], [`emit_load_words`], [`plan_fields`],
//! [`word_offset`]) stays there.
//!
//! [`emit_arg`] lowers one value to its flat word list (a `String` is its
//! `(ptr, len)` pair, an `Int` one word); [`store_value_at`] writes one value's
//! word(s) into a base pointer at a planned offset (the mock residue since LC4).

use cranelift_codegen::ir::{InstBuilder, MemFlagsData, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_object::ObjectModule;

use ck_hir::LocalId;
use ck_span::Span;

use ck_lower::floor_ir::{ExprId, ExprKind, Resolution};

use super::strings::emit_const;
use super::value::{emit_load_words, emit_scalar_value, plan_fields, word_offset};
use super::{CodegenError, LocalSlots, UnitMainBody};

/// Store one value's word(s) into a base pointer at `base_offset` — the write
/// half of the static frame layout, retained for the **mock residue** only
/// since LC4 (the region init and `.append`: run-path stores arrive as
/// pass-emitted `Store` primitives). A transitional **record** literal (a
/// mock `.append` argument) stores its fields at their planned sub-offsets
/// (layout imported from the pass — [`plan_fields`]); a **list** (a mock
/// `state { }` initializer root) stores its single buffer-pointer word; every
/// other value materializes its word list via [`emit_arg`] and stores
/// consecutively.
pub(crate) fn store_value_at(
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
            .store(MemFlagsData::trusted(), buffer, base, base_offset);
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
        fb.ins().store(MemFlagsData::trusted(), value, base, offset);
        offset += word_offset(fb.func.dfg.value_type(value).bytes());
    }
    Ok(())
}

/// Lower one call argument into the flat Cranelift value list the callee is
/// invoked with. A `String` constant expands to the pair `(ptr, len)`; an `Int`
/// to one `i64`; a **reference to a body-local** (a parameter) pushes that
/// local's already-bound value list verbatim; a desugared concat result
/// ([`ExprKind::FlatValue`], LC4) pushes its component words. Other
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
            emit_variant_tag_arg(fb, inputs, *type_id, node.span, out)
        }
        // A composed flat descriptor (LC4) — its component words, in order.
        ExprKind::FlatValue { words, .. } => {
            emit_flat_words(fb, module, inputs, locals, words, out)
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
        // (FS4): `Floor::mmap(64)` as the base address, `address_at` / `load`
        // nested in another call, or a value-returning user fn. A leaf yields one
        // scalar word; a user fn yields its result WORDS — one for a scalar, the
        // `(ptr, len)` pair for a two-word `String` (the concat `++` desugaring's
        // call result), the flattened fields for a record. NOT extended to general
        // call nesting beyond the leaves + a value-returning user fn.
        ExprKind::Call { .. } => super::call::emit_call_words(fb, module, inputs, locals, id, out),
        // A function pointer in argument position (LC7/`FS7a`): one word — the
        // freestanding actor entry passes the hoisted behavior's address to
        // `Supervisor::run` as its opaque handle parameter.
        ExprKind::FuncAddr { .. } => {
            out.push(super::indirect::emit_func_addr(fb, module, inputs, id)?);
            Ok(())
        }
        // An ADDRESS in argument position — one pointer word whatever region
        // it points into: a program-global cell's base (the routing slice's
        // registry cell), or `base + index × stride` off one (the program
        // plex's placed field, owner ruling #43; a list element's slot).
        ExprKind::CellBase { .. } | ExprKind::Offset { .. } => {
            out.push(emit_scalar_value(fb, module, inputs, locals, id)?);
            Ok(())
        }
        _ => Err(CodegenError::Unsupported(node.span)),
    }
}

/// Push a composed flat descriptor's already-computed component words onto
/// `out`, in declaration order. Mechanical — a `String`'s `(position, len)`
/// and a `List`'s identical pair take this one path because they are the same
/// declared shape.
fn emit_flat_words(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &LocalSlots,
    words: &[ExprId],
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    for &word in words {
        out.push(emit_scalar_value(fb, module, inputs, locals, word)?);
    }
    Ok(())
}

/// Push a bare-variant reference's integer tag word (P2.3) onto `out` —
/// extracted from [`emit_arg`] for the R4 fn-LoC cap.
fn emit_variant_tag_arg(
    fb: &mut FunctionBuilder,
    inputs: &UnitMainBody<'_>,
    type_id: ck_hir::TypeId,
    span: Span,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    let tag = inputs
        .variants
        .lookup(type_id)
        .ok_or(CodegenError::Unsupported(span))?;
    out.push(fb.ins().iconst(cranelift_codegen::ir::types::I64, tag));
    Ok(())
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
