//! Call-argument materialization, including **String concatenation** (slice S2).
//!
//! [`emit_arg`] lowers one call argument to the flat Cranelift value list its
//! callee is invoked with: a `String` literal expands to `(ptr, len)`, an `Int`
//! literal to one `i64`, a reference to a body-local pushes that local's bound
//! values, and — the S2 addition — a `+` over `String` operands lowers to a
//! runtime concatenation.
//!
//! **Concatenation composes two floor leaves, no concat-specific primitive**
//! (the project owner's decision): evaluate both operands to `(ptr, len)` pairs,
//! `ck_rt_alloc(len_l + len_r)` a fresh block (the R1–R7 interim host allocator —
//! `ck_rt::entry::ck_rt_alloc`), then `memcpy` the left bytes then the right into
//! it, yielding `(result_ptr, len_l + len_r)`. Operands may themselves be nested
//! concatenations, so evaluation recurses. Phase 2's records / collections reuse
//! the *same* `ck_rt_alloc` leaf — this module owns only the String-shaped copy.
//!
//! Integer `+` is unaffected: it is lowered by the codegen root's `emit_value`
//! (`iadd`), which serves the `-> Int` return path; this module's `+` arm is only
//! reached in *argument* position, where the operands are String-shaped.

use cranelift_codegen::ir::{AbiParam, InstBuilder, Type, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{Linkage, Module};
use cranelift_object::ObjectModule;

use ck_lower::floor_ir::{BinOp, ConstVal, ExprId, ExprKind, Resolution};

use super::strings::{emit_bytes, emit_const};
use super::{CodegenError, UnitMainBody};

/// The floor's interim host-allocator leaf (`ck_rt::entry::ck_rt_alloc`), imported
/// and resolved against `libck_rt.a` at link time. `*mut u8 ck_rt_alloc(usize)`.
const ALLOC_SYMBOL: &str = "ck_rt_alloc";

/// The C library's `memcpy`, available because the driver links the program
/// against a static libc (`cc -static`). `void *memcpy(void *dst, const void
/// *src, size_t n)` — the copy leaf concatenation composes with the allocator.
const MEMCPY_SYMBOL: &str = "memcpy";

/// The C library's `memcmp`, available the same way as [`MEMCPY_SYMBOL`] (static
/// libc). `int memcmp(const void *a, const void *b, size_t n)` — the byte-compare
/// leaf `String` equality (P2.5) composes with a length check. Returns `0` iff the
/// first `n` bytes are equal; `n == 0` returns `0` without reading either pointer.
const MEMCMP_SYMBOL: &str = "memcmp";

/// Lower one call argument into the flat Cranelift value list the callee is
/// invoked with. A `String` literal expands to the pair `(ptr, len)`; an `Int`
/// literal to one `i64`; a **reference to a body-local** (a parameter) pushes that
/// local's already-bound value list verbatim; and a `+` over `String` operands
/// lowers to a runtime concatenation whose `(ptr, len)` result is pushed. Other
/// argument forms are outside this frame.
pub(crate) fn emit_arg(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &super::LocalSlots,
    id: ExprId,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    let node = inputs.body.expr(id);
    match &node.kind {
        // A folded constant (LC2): an `Int` one word, a `String` its
        // `(ptr, len)` pair — the value is on the node, never span-read.
        ExprKind::Const(c) => emit_const(fb, module, c, inputs.pointer, out),
        // A primitive scalar op (LC2) yields one word.
        ExprKind::IntOp { .. } => {
            let value = super::value::emit_scalar_value(fb, module, inputs, locals, id)?;
            out.push(value);
            Ok(())
        }
        ExprKind::Ref(Resolution::Local(local_id)) => {
            emit_local_arg(fb, module, inputs, locals, *local_id, node.span, out)
        }
        // A bare-variant reference (`Color::Green`) is its integer tag — one
        // `i64` word (P2.3) — so it embeds as a record field and flows into an
        // effect op exactly like an `Int`.
        ExprKind::Ref(Resolution::Variant(type_id)) => {
            let tag = inputs
                .variants
                .lookup(*type_id)
                .ok_or(CodegenError::Unsupported(node.span))?;
            out.push(fb.ins().iconst(types::I64, tag));
            Ok(())
        }
        ExprKind::BinaryOp {
            op: BinOp::Add,
            lhs: _,
            rhs: _,
        } => {
            let (ptr, len) = emit_string_expr(fb, module, inputs, locals, id)?;
            out.push(ptr);
            out.push(len);
            Ok(())
        }
        // A transitional record projection (a mock-region / list-element
        // read): its value(s) push straight onto the argument list — an `Int`
        // field one `i64`, a `String` field the `(ptr, len)` pair — so a field
        // can flow into an effect op or another record.
        ExprKind::FieldAccess { .. } => {
            super::value::emit_field_values(fb, module, inputs, locals, id, out)
        }
        // A desugared frame-field read (LC3): its pass-computed word(s) push
        // straight onto the argument list, exactly like the projection above.
        ExprKind::Load { .. } => super::value::emit_load_words(fb, module, inputs, locals, id, out),
        // An index-read (P2.4): its element value(s) push straight onto the
        // argument list — a scalar element one `i64`, a `String` element the
        // `(ptr, len)` pair — so `xs[i]` flows into an effect op or a record.
        ExprKind::Index { .. } => {
            super::list::emit_index_values(fb, module, inputs, locals, id, out)
        }
        // An intrinsic-leaf / value-returning-user call in argument position
        // (FS4): `Memory::os_acquire(64)` as the `region` argument, `handle_at` /
        // `load` nested in another call. Each yields one scalar word. NOT extended
        // to general call nesting — only the leaves + a value-returning user fn.
        ExprKind::Call { .. } => {
            let value = super::call::emit_call_value(fb, module, inputs, locals, id)?;
            out.push(value);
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
    locals: &super::LocalSlots,
    local_id: ck_hir::LocalId,
    span: ck_span::Span,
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

/// Evaluate a `String`-valued expression to its `(ptr, len)` pair. The String
/// operands S2 admits: a literal (materialized via [`emit_string`]), a reference
/// to a body-local String parameter (its bound `(ptr, len)` slot), or a nested
/// `+` concatenation (recursing through [`emit_concat`]). Any other form — or a
/// local that is not the two-value `(ptr, len)` shape (e.g. an `Int`) — is outside
/// this slice's String frame.
fn emit_string_expr(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &super::LocalSlots,
    id: ExprId,
) -> Result<(Value, Value), CodegenError> {
    let node = inputs.body.expr(id);
    if let ExprKind::Const(ConstVal::Str(s)) = &node.kind {
        return emit_bytes(fb, module, s.as_bytes(), inputs.pointer);
    }
    if let ExprKind::Ref(Resolution::Local(local_id)) = &node.kind {
        let values = locals
            .get(local_id)
            .ok_or(CodegenError::Unsupported(node.span))?;
        let [ptr, len] = values.as_slice() else {
            return Err(CodegenError::Unsupported(node.span));
        };
        return Ok((*ptr, *len));
    }
    if let ExprKind::BinaryOp { op: BinOp::Add, .. } = &node.kind {
        return emit_concat(fb, module, inputs, locals, id);
    }
    Err(CodegenError::Unsupported(node.span))
}

/// Lower a `String` concatenation `lhs + rhs` to a runtime `(ptr, len)` pair:
/// evaluate both operands to their pairs, `ck_rt_alloc(len_l + len_r)` a fresh
/// block, `memcpy` the left bytes to the front and the right bytes after them, and
/// return `(result_ptr, len_l + len_r)`. All lengths are pointer-width (matching
/// the `String` `(ptr, usize)` shape), so their sum feeds `ck_rt_alloc`'s `usize`
/// and `memcpy`'s `size_t` directly.
fn emit_concat(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    inputs: &UnitMainBody<'_>,
    locals: &super::LocalSlots,
    id: ExprId,
) -> Result<(Value, Value), CodegenError> {
    let node = inputs.body.expr(id);
    let ExprKind::BinaryOp {
        op: BinOp::Add,
        lhs,
        rhs,
    } = &node.kind
    else {
        return Err(CodegenError::Unsupported(node.span));
    };
    let (lptr, llen) = emit_string_expr(fb, module, inputs, locals, *lhs)?;
    let (rptr, rlen) = emit_string_expr(fb, module, inputs, locals, *rhs)?;

    let total = fb.ins().iadd(llen, rlen);
    let dst = emit_alloc(fb, module, inputs.pointer, total)?;
    emit_memcpy(fb, module, inputs.pointer, (dst, lptr, llen))?;
    let dst_tail = fb.ins().iadd(dst, llen);
    emit_memcpy(fb, module, inputs.pointer, (dst_tail, rptr, rlen))?;
    Ok((dst, total))
}

/// Import and call the floor's [`ALLOC_SYMBOL`] (`*mut u8 ck_rt_alloc(usize)`),
/// returning the allocated block's pointer. Re-declaring the same import with the
/// same signature is idempotent in the object module (it returns the existing id).
pub(super) fn emit_alloc(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    n: Value,
) -> Result<Value, CodegenError> {
    let mut sig = module.make_signature();
    sig.params.push(AbiParam::new(pointer));
    sig.returns.push(AbiParam::new(pointer));
    let func_id = module
        .declare_function(ALLOC_SYMBOL, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    let call = fb.ins().call(func_ref, &[n]);
    Ok(fb.inst_results(call)[0])
}

/// Import and call libc's [`MEMCPY_SYMBOL`] (`void *memcpy(void *dst, const void
/// *src, size_t n)`) to copy `n` bytes from `src` to `dst`. `parts` is
/// `(dst, src, n)`; the returned `dst` is discarded (the caller already holds it).
/// Shared with the list-append copy-grow (E4, `super::list`) so growth reuses the
/// same copy leaf String concatenation composes with. A `n == 0` copy is a safe
/// no-op (an append from an empty list copies nothing).
pub(super) fn emit_memcpy(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    parts: (Value, Value, Value),
) -> Result<(), CodegenError> {
    let (dst, src, n) = parts;
    let mut sig = module.make_signature();
    sig.params.push(AbiParam::new(pointer));
    sig.params.push(AbiParam::new(pointer));
    sig.params.push(AbiParam::new(pointer));
    sig.returns.push(AbiParam::new(pointer));
    let func_id = module
        .declare_function(MEMCPY_SYMBOL, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    fb.ins().call(func_ref, &[dst, src, n]);
    Ok(())
}

/// Import and call libc's [`MEMCMP_SYMBOL`] (`int memcmp(const void *a, const
/// void *b, size_t n)`) to byte-compare `n` bytes of `a` and `b`, returning the
/// C `int` result (`i32`, zero iff equal) — the byte-compare leaf `String`
/// equality composes with a length check. `parts` is `(a, b, n)`; the caller must
/// only invoke this with `n` bytes known present in both blocks (guard `n == 0`
/// and differing lengths upstream). Idempotent import, like [`emit_alloc`].
pub(super) fn emit_memcmp(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    pointer: Type,
    parts: (Value, Value, Value),
) -> Result<Value, CodegenError> {
    let (a, b, n) = parts;
    let mut sig = module.make_signature();
    sig.params.push(AbiParam::new(pointer));
    sig.params.push(AbiParam::new(pointer));
    sig.params.push(AbiParam::new(pointer));
    sig.returns.push(AbiParam::new(types::I32));
    let func_id = module
        .declare_function(MEMCMP_SYMBOL, Linkage::Import, &sig)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let func_ref = module.declare_func_in_func(func_id, fb.func);
    let call = fb.ins().call(func_ref, &[a, b, n]);
    Ok(fb.inst_results(call)[0])
}
