//! Constant materialization — the `(ptr, len)` / immediate-word emission split
//! out of the codegen root so the root stays under the file-LoC cap. Since LC2
//! a literal's **value rides on the Floor IR node** ([`ConstVal`] — the pass
//! folded it from source), so this module only materializes: a `String`
//! constant becomes a read-only data symbol plus its address and byte length
//! (matching the floor leaf's `*const u8` / `usize` C-ABI parameter pair); an
//! `Int` / `Bool` becomes one `iconst`.

use cranelift_codegen::ir::{InstBuilder, Type, Value, types};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{DataDescription, Module};
use cranelift_object::ObjectModule;

use ck_span::Span;

use ck_hir::LeafRepr;
use ck_lower::floor_ir::ConstVal;
use ck_lower::layout::ClifRepr;

use super::CodegenError;

/// Materialize one constant's Cranelift value list into `out`: an `Int` is one
/// `i64` `iconst`, a `Bool` one `i8` `iconst` (`0`/`1`), a `String` the
/// `(ptr, len)` pair over its decoded bytes ([`emit_bytes`]).
pub(super) fn emit_const(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    value: &ConstVal,
    pointer: Type,
    out: &mut Vec<Value>,
) -> Result<(), CodegenError> {
    match value {
        ConstVal::Int { bits, ty } => out.push(emit_int_const(fb, *bits, *ty)),
        ConstVal::Bool(b) => out.push(fb.ins().iconst(types::I8, i64::from(*b))),
        ConstVal::Float { bits, ty } => out.push(emit_float_const(fb, *bits, *ty)),
        ConstVal::Str(s) => {
            let (ptr, len) = emit_bytes(fb, module, s.as_bytes(), pointer)?;
            out.push(ptr);
            out.push(len);
        }
    }
    Ok(())
}

/// Materialize one **scalar** constant's single Cranelift word — an `Int`
/// (`i64`) or a `Bool` (`i8`). A `String` constant is two words and not a
/// scalar: [`CodegenError::Unsupported`] at `span`.
pub(super) fn emit_scalar_const(
    fb: &mut FunctionBuilder,
    value: &ConstVal,
    span: Span,
) -> Result<Value, CodegenError> {
    match value {
        ConstVal::Int { bits, ty } => Ok(emit_int_const(fb, *bits, *ty)),
        ConstVal::Bool(b) => Ok(fb.ins().iconst(types::I8, i64::from(*b))),
        ConstVal::Float { bits, ty } => Ok(emit_float_const(fb, *bits, *ty)),
        ConstVal::Str(_) => Err(CodegenError::Unsupported(span)),
    }
}

/// Materialize one **integer** constant's single Cranelift word at its
/// manifest width (B2): the repr's machine width ([`ClifRepr::of_leaf`], the
/// generic `(float, size)` law) selects the
/// `iconst` type, so a bare `Int` is one `i64` but `21::<u8>` is a genuine `I8`,
/// `100::<u16>` an `I16`, `i32` an `I32` — the value flows as its real Cranelift
/// width, never an i64 flatten. Dispatched mechanically on the tag's repr
/// (`clif_type`), the primitive-op tier, no floor leaf. The int twin of
/// [`emit_float_const`]. `bits` is the value as an `i64`; `iconst` masks it to
/// the target width (the low byte for `I8`, etc.).
pub(super) fn emit_int_const(fb: &mut FunctionBuilder, bits: i64, ty: LeafRepr) -> Value {
    fb.ins()
        .iconst(super::value::clif_type(ClifRepr::of_leaf(ty)), bits)
}

/// Materialize one float constant's single Cranelift word: an `f64`-tagged
/// literal becomes an `f64const`; an `f8`/`f16`/`f32`-tagged literal an
/// `f32const` over the value at f32 precision — the narrow tags share the
/// lowered `f32` repr (A4b, `plan_values.md` §3a), so a literal of any of the
/// three is the same native SSE constant with no soft-float libcall. Dispatched
/// mechanically on the repr's machine width ([`ClifRepr::of_leaf`]). The primitive-op
/// tier, no floor leaf. `bits` is the literal's value as its `f64` bit pattern
/// (`ck_lower`'s one float reader), narrowed to `f32` for the collapsed repr.
pub(super) fn emit_float_const(fb: &mut FunctionBuilder, bits: u64, ty: LeafRepr) -> Value {
    match ClifRepr::of_leaf(ty) {
        ClifRepr::F64 => fb.ins().f64const(f64::from_bits(bits)),
        // Reason: the f64 → f32 narrowing IS the A4b repr collapse — the
        // f8/f16/f32 tags share the lowered f32 repr, so reduced precision is
        // the documented semantics here, not an accident.
        #[allow(clippy::cast_possible_truncation)]
        _ => fb.ins().f32const(f64::from_bits(bits) as f32),
    }
}

/// Materialize an arbitrary byte buffer as a runtime `(ptr, len)` pair: define
/// the bytes as a private read-only data symbol and return the symbol's address
/// plus byte length (both pointer-width). Unlike [`emit_string`], the bytes are
/// taken verbatim — no quote-stripping, no escape decoding — so this serves
/// non-literal static text such as an assert's predicate *source* text.
pub(super) fn emit_bytes(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    bytes: &[u8],
    pointer: Type,
) -> Result<(Value, Value), CodegenError> {
    let len = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
    let data_id = module
        .declare_anonymous_data(false, false)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let mut data = DataDescription::new();
    // The trailing NUL Floor.ck's `openat` leaf documents ("the trailing NUL
    // riding in the source literal"): every string constant's rodata carries
    // one NUL past its content so a kernel C-string read terminates at the
    // literal's end, never in the neighboring symbol. `len` excludes it — the
    // (ptr, len) value is unchanged.
    let mut terminated = bytes.to_vec();
    terminated.push(0);
    data.define(terminated.into_boxed_slice());
    module
        .define_data(data_id, &data)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let gv = module.declare_data_in_func(data_id, fb.func);
    let ptr = fb.ins().symbol_value(pointer, gv);
    let len_val = fb.ins().iconst(pointer, len);
    Ok((ptr, len_val))
}
