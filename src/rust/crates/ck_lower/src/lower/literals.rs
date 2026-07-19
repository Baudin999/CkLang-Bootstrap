//! The literal readers (LC2's fold-once discipline) — split from `lower.rs`
//! to keep it under the R3 per-file line-count cap.

use ck_span::Span;

use super::LowerError;

/// Parse an `Int` literal's value from its source span (LC2: folded here, once
/// — the manifest-read discipline's single reader).
pub(super) fn read_int(src: &str, span: Span) -> Result<i64, LowerError> {
    src.get(span.start.0 as usize..span.end.0 as usize)
        // A pinned literal's span covers its value turbofish too
        // (`42::<u8>`, the universal-pin spelling) — the VALUE is everything
        // before the `::` (MA1.4; the pin itself was consumed at check time).
        .map(|t| t.split("::").next().unwrap_or(t))
        .and_then(|t| t.trim().parse::<i64>().ok())
        .ok_or(LowerError::IntLiteral(span))
}

/// Parse a `Float` literal's value from its source span, returned as the
/// `f64` **bit pattern** (A3: folded here, once — the float sibling of
/// [`read_int`]). Like the integer reader, a pinned literal's span may cover
/// its value turbofish (`3.14::<f32>`), so the VALUE is everything before the
/// `::`. The lexer already validated the float notation, so a parse failure
/// here is defensive.
pub(super) fn read_float(src: &str, span: Span) -> Result<u64, LowerError> {
    src.get(span.start.0 as usize..span.end.0 as usize)
        .map(|t| t.split("::").next().unwrap_or(t))
        .and_then(|t| t.trim().parse::<f64>().ok())
        .map(f64::to_bits)
        .ok_or(LowerError::FloatLiteral(span))
}

/// Decode a `Char` literal (B3) to its Unicode scalar value (code point) as an
/// `i64` — the width-carrying [`crate::floor_ir::ConstVal::Int`] the pass tags
/// the `Char` leaf's repr folds to. Strips the `'` delimiters and decodes the same
/// conservative floor escape table as [`read_str`] (plus `\'`), mirroring the
/// lexer's `consume_one_logical_char` one-for-one. The lexer already validated
/// the literal is exactly one logical char, so anything else here is defensive.
pub(super) fn read_char(src: &str, span: Span) -> Result<i64, LowerError> {
    let text = src
        .get(span.start.0 as usize..span.end.0 as usize)
        .ok_or(LowerError::CharLiteral(span))?
        .trim();
    let inner = text
        .strip_prefix('\'')
        .and_then(|t| t.strip_suffix('\''))
        .ok_or(LowerError::CharLiteral(span))?;
    let mut chars = inner.chars();
    let decoded = match chars.next().ok_or(LowerError::CharLiteral(span))? {
        '\\' => match chars.next() {
            Some('\\') => '\\',
            Some('n') => '\n',
            Some('t') => '\t',
            Some('r') => '\r',
            Some('0') => '\0',
            Some('\'') => '\'',
            _ => return Err(LowerError::CharLiteral(span)),
        },
        c => c,
    };
    // Exactly one logical char — a trailing byte means a malformed span.
    if chars.next().is_some() {
        return Err(LowerError::CharLiteral(span));
    }
    Ok(i64::from(u32::from(decoded)))
}

/// Decode a `Bool` literal (B4) to its truth word (`1` for `true`, `0` for
/// `false`) as an `i64` — the value the pass tags with the `Bool` leaf's repr,
/// carried in the width-carrying [`crate::floor_ir::ConstVal::Int`] carrier
/// (codegen masks it to the `I8` repr). The lexer already validated the keyword,
/// so any other span text is a defensive [`LowerError::BoolLiteral`].
pub(super) fn read_bool(src: &str, span: Span) -> Result<i64, LowerError> {
    let text = src
        .get(span.start.0 as usize..span.end.0 as usize)
        .ok_or(LowerError::BoolLiteral(span))?
        .trim();
    match text {
        "true" => Ok(1),
        "false" => Ok(0),
        _ => Err(LowerError::BoolLiteral(span)),
    }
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
    // The span may include a trailing coercion turbofish (`"hi"::<String<64>>`,
    // values V4) — so scan from the opening `"` to the first UNESCAPED closing
    // `"` and stop there, decoding escapes as we go; anything after the close
    // (the turbofish) is not part of the literal's bytes.
    let inner = text.strip_prefix('"').ok_or(LowerError::StrLiteral(span))?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Ok(out),
            '\\' => out.push(match chars.next() {
                Some('\\') => '\\',
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some('0') => '\0',
                Some('"') => '"',
                _ => return Err(LowerError::StrLiteral(span)),
            }),
            _ => out.push(c),
        }
    }
    // No closing quote found (defensive — the lexer validated the token).
    Err(LowerError::StrLiteral(span))
}

/// Decode a backtick **pattern literal**'s text from its source span: strip the
/// `` ` `` delimiters and take the raw, unescaped span between them. A `Pattern`
/// is a `newtype` over `String<256>` (`plan_literals` §3), so it materializes as
/// an ordinary string value; the pattern DSL inside is opaque to lowering (the
/// bounded-regular engine of slice 8 interprets it) — hence NO escape decoding,
/// the bytes pass through verbatim. The lexer already validated the delimiters,
/// so a failure here is defensive.
pub(super) fn read_pattern(src: &str, span: Span) -> Result<String, LowerError> {
    let text = src
        .get(span.start.0 as usize..span.end.0 as usize)
        .ok_or(LowerError::StrLiteral(span))?
        .trim();
    let inner = text.strip_prefix('`').ok_or(LowerError::StrLiteral(span))?;
    let inner = inner
        .strip_suffix('`')
        .ok_or(LowerError::StrLiteral(span))?;
    Ok(inner.to_owned())
}
