//! `String` literal lowering — the `(ptr, len)` materialization split out of the
//! codegen root so the root stays under the file-LoC cap. A `String` argument (a
//! literal today) lowers to a read-only data symbol plus its address and byte
//! length, matching the floor leaf's `*const u8` / `usize` C-ABI parameter pair.

use cranelift_codegen::ir::{InstBuilder, Type, Value};
use cranelift_frontend::FunctionBuilder;
use cranelift_module::{DataDescription, Module};
use cranelift_object::ObjectModule;

use ck_span::Span;

use super::CodegenError;

/// Lower a `String` literal to a runtime `(ptr, len)` pair: define its unescaped
/// UTF-8 bytes as a private read-only data symbol and materialize the symbol's
/// address plus byte length (both pointer-width, matching the floor leaf's
/// `*const u8` / `usize` C-ABI parameters). An anonymous data symbol per literal
/// avoids name clashes when a body holds several strings.
pub(super) fn emit_string(
    fb: &mut FunctionBuilder,
    module: &mut ObjectModule,
    src: &str,
    span: Span,
    pointer: Type,
) -> Result<(Value, Value), CodegenError> {
    let bytes = read_str_bytes(src, span)?;
    emit_bytes(fb, module, &bytes, pointer)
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

/// Recover a `String` literal's unescaped bytes from its source span: trim the
/// span's whitespace trivia (a literal's value never spans surrounding
/// whitespace — the same trim the type checker's emptiness split uses), strip the
/// surrounding `"` delimiters, and decode the conservative floor escape table.
fn read_str_bytes(src: &str, span: Span) -> Result<Vec<u8>, CodegenError> {
    let text = src
        .get(span.start.0 as usize..span.end.0 as usize)
        .ok_or(CodegenError::StrLiteral(span))?
        .trim();
    let inner = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .ok_or(CodegenError::StrLiteral(span))?;
    decode_escapes(inner, span)
}

/// Decode the conservative floor string-escape table (`\\`, `\"`, `\n`, `\t`,
/// `\r`, `\0`) into raw UTF-8 bytes, mirroring the lexer's `consume_string_escape`
/// table one-for-one. The lexer already validated escapes at lex time, so an
/// unknown escape here is a defensive [`CodegenError::StrLiteral`], not a path a
/// clean front-end reaches.
fn decode_escapes(inner: &str, span: Span) -> Result<Vec<u8>, CodegenError> {
    let mut out = Vec::with_capacity(inner.len());
    let mut chars = inner.chars();
    let mut buf = [0u8; 4];
    while let Some(c) = chars.next() {
        let decoded = if c == '\\' {
            match chars.next() {
                Some('\\') => '\\',
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some('0') => '\0',
                Some('"') => '"',
                _ => return Err(CodegenError::StrLiteral(span)),
            }
        } else {
            c
        };
        out.extend_from_slice(decoded.encode_utf8(&mut buf).as_bytes());
    }
    Ok(out)
}
