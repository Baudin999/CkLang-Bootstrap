//! The literal readers (LC2's fold-once discipline) — split from `lower.rs`
//! to keep it under the R3 per-file line-count cap.

use ck_span::Span;

use super::LowerError;

/// Parse an `Int` literal's value from its source span (LC2: folded here, once
/// — the manifest-read discipline's single reader).
pub(super) fn read_int(src: &str, span: Span) -> Result<i64, LowerError> {
    src.get(span.start.0 as usize..span.end.0 as usize)
        // A pinned literal's span covers its value turbofish too
        // (`42::<U8>`, the universal-pin spelling) — the VALUE is everything
        // before the `::` (MA1.4; the pin itself was consumed at check time).
        .map(|t| t.split("::").next().unwrap_or(t))
        .and_then(|t| t.trim().parse::<i64>().ok())
        .ok_or(LowerError::IntLiteral(span))
}

/// Parse a `Float` literal's value from its source span, returned as the
/// `f64` **bit pattern** (A3: folded here, once — the float sibling of
/// [`read_int`]). Like the integer reader, a pinned literal's span may cover
/// its value turbofish (`3.14::<F32>`), so the VALUE is everything before the
/// `::`. The lexer already validated the float notation, so a parse failure
/// here is defensive.
pub(super) fn read_float(src: &str, span: Span) -> Result<u64, LowerError> {
    src.get(span.start.0 as usize..span.end.0 as usize)
        .map(|t| t.split("::").next().unwrap_or(t))
        .and_then(|t| t.trim().parse::<f64>().ok())
        .map(f64::to_bits)
        .ok_or(LowerError::FloatLiteral(span))
}

/// Decode a `String` literal's unescaped text from its source span: trim the
/// span's whitespace trivia, strip the `"` delimiters, and decode the
/// conservative floor escape table (`\\` `\"` `\n` `\t` `\r` `\0`), mirroring
/// the lexer's `consume_string_escape` one-for-one. The lexer already
/// validated escapes, so a failure here is defensive.
pub(super) fn read_str(src: &str, span: Span) -> Result<String, LowerError> {
    let text = src
        .get(span.start.0 as usize..span.end.0 as usize)
        .ok_or(LowerError::StrLiteral(span))?
        .trim();
    let inner = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .ok_or(LowerError::StrLiteral(span))?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next() {
            Some('\\') => '\\',
            Some('n') => '\n',
            Some('t') => '\t',
            Some('r') => '\r',
            Some('0') => '\0',
            Some('"') => '"',
            _ => return Err(LowerError::StrLiteral(span)),
        });
    }
    Ok(out)
}
