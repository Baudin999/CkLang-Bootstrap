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

use ck_lower::floor_ir::ConstVal;
use ck_lower::layout::FloatWidth;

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
        ConstVal::Int(v) => out.push(fb.ins().iconst(types::I64, *v)),
        ConstVal::Bool(b) => out.push(fb.ins().iconst(types::I8, i64::from(*b))),
        ConstVal::Float { bits, width } => out.push(emit_float_const(fb, *bits, *width)?),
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
        ConstVal::Int(v) => Ok(fb.ins().iconst(types::I64, *v)),
        ConstVal::Bool(b) => Ok(fb.ins().iconst(types::I8, i64::from(*b))),
        ConstVal::Float { bits, width } => emit_float_const(fb, *bits, *width),
        ConstVal::Str(_) => Err(CodegenError::Unsupported(span)),
    }
}

/// Materialize one float constant's single Cranelift word: an `F64` literal
/// becomes an `f64const`, an `F32` literal an `f32const` (A4 — the pinned
/// same-width literal an `f32` conversion result is compared against) over the
/// parsed value — the primitive-op tier, no floor leaf. `bits` is the literal's
/// value as its `f64` bit pattern (`ck_lower`'s one float reader), narrowed to
/// `f32` for the `F32` case. `F16`/`F8` have no clean freestanding native
/// materialization (`F16` needs soft-float libcalls; `F8` has no machine float
/// type), so each is an honest backend error — deferred, not faked.
pub(super) fn emit_float_const(
    fb: &mut FunctionBuilder,
    bits: u64,
    width: FloatWidth,
) -> Result<Value, CodegenError> {
    match width {
        FloatWidth::F64 => Ok(fb.ins().f64const(f64::from_bits(bits))),
        #[allow(clippy::cast_possible_truncation)]
        FloatWidth::F32 => Ok(fb.ins().f32const(f64::from_bits(bits) as f32)),
        FloatWidth::F8 | FloatWidth::F16 => Err(CodegenError::Backend(
            "f8/f16 float literals have no clean freestanding codegen yet (deferred)".to_owned(),
        )),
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
    data.define(bytes.to_vec().into_boxed_slice());
    module
        .define_data(data_id, &data)
        .map_err(|e| CodegenError::Backend(e.to_string()))?;
    let gv = module.declare_data_in_func(data_id, fb.func);
    let ptr = fb.ins().symbol_value(pointer, gv);
    let len_val = fb.ins().iconst(pointer, len);
    Ok((ptr, len_val))
}
