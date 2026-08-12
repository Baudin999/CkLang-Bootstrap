//! The **one** decoder for a `String` literal's bytes — the single store of the
//! conservative floor escape table (`\\` `\"` `\n` `\t` `\r` `\0`), which the
//! lexer's `consume_string_escape` validates and which every later stage must
//! agree with byte-for-byte.
//!
//! It lives here, at the bottom of the graph beside [`crate::Lit`], because two
//! stages need the same answer and a second copy would drift:
//!
//! - the **type checker** measures a literal to type it. `plan_values_02.md` §2
//!   defines the measure as the `String`'s **UTF-8 byte length** — the bytes of
//!   the *value*, never of its source spelling — and that measure both picks the
//!   `2^k` bucket and fit-gates §1.4's coercion (E0715). Measuring the raw
//!   spelling would count `\"` as two bytes and reject correct source.
//! - the **lowering pass** emits those same bytes into the data section.
//!
//! One table, one function, both callers.

/// Decode a `String` literal token's value from its **source text**, which must
/// start at the opening `"`. Scanning stops at the first UNESCAPED closing `"`,
/// so trailing source that is not part of the literal — a coercion target
/// (`"hi"::String<8>`, `plan_values_02.md` §1b) — is ignored rather than
/// decoded.
///
/// `None` when the text is not a well-formed literal: no opening `"`, no closing
/// `"`, or an escape outside the floor table. The lexer has already validated
/// every token that reaches here, so `None` is a defensive path, not a
/// diagnostic channel.
#[must_use]
pub fn decode_str_literal(text: &str) -> Option<String> {
    let inner = text.strip_prefix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => out.push(match chars.next()? {
                '\\' => '\\',
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                '0' => '\0',
                '"' => '"',
                _ => return None,
            }),
            _ => out.push(c),
        }
    }
    // No closing quote (defensive — the lexer validated the token).
    None
}

/// The `plan_values_02.md` §2 **measure** of a `String` literal: the UTF-8 byte
/// length of its decoded value. `None` for a malformed token (see
/// [`decode_str_literal`]).
#[must_use]
pub fn str_literal_measure(text: &str) -> Option<u64> {
    decode_str_literal(text).map(|s| s.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_measures_its_own_bytes() {
        assert_eq!(str_literal_measure("\"hello\""), Some(5));
        assert_eq!(str_literal_measure("\"\""), Some(0));
    }

    #[test]
    fn an_escape_measures_one_byte_not_two() {
        // The defect this function exists to prevent: a 62-byte HTML fragment
        // carrying four `\"` measures 66 in its source spelling and 62 as a
        // value — and only the latter may gate a diagnostic.
        assert_eq!(str_literal_measure(r#""a\"b""#), Some(3));
        assert_eq!(str_literal_measure(r#""\n\t\r\0\\""#), Some(5));
    }

    #[test]
    fn a_trailing_coercion_target_is_not_part_of_the_value() {
        assert_eq!(str_literal_measure("\"hi\"::String<8>"), Some(2));
        assert_eq!(
            decode_str_literal("\"hi\"::String<8>").as_deref(),
            Some("hi")
        );
    }

    #[test]
    fn a_multibyte_char_measures_its_utf8_length() {
        assert_eq!(str_literal_measure("\"é\""), Some(2));
    }

    #[test]
    fn a_malformed_token_decodes_to_nothing() {
        assert_eq!(str_literal_measure("hi"), None);
        assert_eq!(str_literal_measure("\"unterminated"), None);
        assert_eq!(str_literal_measure(r#""\q""#), None);
    }
}
