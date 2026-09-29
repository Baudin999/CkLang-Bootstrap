//! The literal readers (LC2's fold-once discipline) **and the fold itself** —
//! split from `lower.rs` to keep it under the R3 per-file line-count cap. The
//! walk's literal arm lives beside the readers it calls, so a new literal form
//! adds its reader and its `ExprKind::Const` decision in one place.

use ck_hir::{self as hir, ExprId as HirExprId};
use ck_span::Span;

use crate::floor_ir::{ConstVal, ExprId, ExprKind};

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Fold a literal into its primitive [`ExprKind::Const`] (LC2) at its
    /// **intrinsic** width — the literal self-types (`plan_values_02.md`
    /// §1.1), so an `Int` is always the default int word and a `Float` the
    /// default float word; a `Char` decodes to its code point at its leaf's
    /// 32-bit unsigned repr, a `Bool` to its `0`/`1` truth word at its leaf's
    /// 8-bit unsigned repr, a `String` decodes its escapes. When the checker
    /// typed the node at a *different* leaf — the coercion turbofish
    /// `21::<u8>` — the const rides the ONE [`Lowering::coerce`] entry
    /// (`convert_lower`); Cranelift constant-folds the wrap, so the emitted
    /// code is still a single `iconst` at the target width.
    pub(super) fn lower_lit(
        &mut self,
        hid: HirExprId,
        lit: hir::Lit,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (kind, intrinsic) = match lit {
            hir::Lit::Int => (
                ExprKind::Const(ConstVal::Int {
                    bits: read_int(self.src, span)?,
                    ty: ck_hir::LeafRepr::word_int(),
                }),
                Some(ck_hir::LeafRepr::word_int()),
            ),
            hir::Lit::Float => (
                ExprKind::Const(ConstVal::Float {
                    bits: read_float(self.src, span)?,
                    ty: ck_hir::LeafRepr::word_float(),
                }),
                Some(ck_hir::LeafRepr::word_float()),
            ),
            hir::Lit::Str => (
                ExprKind::Const(ConstVal::Str(read_str(self.src, span)?.into_boxed_str())),
                None,
            ),
            // A pattern literal materializes as its raw string value (a
            // `Pattern` is a `newtype` over `String<256>`, `plan_literals` §3) —
            // the same `(ptr, len)` string decision as `Str`, reading the
            // opaque span between the backticks. The DSL inside stays opaque to
            // lowering (slice 8's engine interprets it).
            hir::Lit::Pattern => (
                ExprKind::Const(ConstVal::Str(
                    read_pattern(self.src, span)?.into_boxed_str(),
                )),
                None,
            ),
            hir::Lit::Char => (
                ExprKind::Const(ConstVal::Int {
                    bits: read_char(self.src, span)?,
                    ty: self
                        .leaf_ty_of(hid)
                        .unwrap_or(ck_hir::LeafRepr::unsigned_word(32)),
                }),
                None,
            ),
            hir::Lit::Bool => (
                ExprKind::Const(ConstVal::Int {
                    bits: read_bool(self.src, span)?,
                    ty: self
                        .leaf_ty_of(hid)
                        .unwrap_or(ck_hir::LeafRepr::unsigned_word(8)),
                }),
                None,
            ),
            // An exotic literal (`2026-07-20`) carries its `from_literal`-folded
            // representation word (slice 8d-i·b); it lowers by [`Self::typed_lit_const`].
            hir::Lit::Typed(_tid, bits) => (self.typed_lit_const(hid, bits), None),
        };
        let id = self.builder.alloc(kind, span);
        self.record_type(id, hid);
        Ok(match intrinsic {
            Some(from) => {
                let to = self.types.types.get(&hid).cloned();
                self.coerce(id, Some(from), to, span)?
            }
            None => id,
        })
    }
}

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
/// span's whitespace trivia, then hand the token to
/// [`ck_hir::decode_str_literal`] — the ONE store of the conservative floor
/// escape table (`\\` `\"` `\n` `\t` `\r` `\0`), which mirrors the lexer's
/// `consume_string_escape` one-for-one and which the type checker measures the
/// same literal with. Two stages, one table: the bytes the checker *sizes* the
/// slot from are exactly the bytes emitted here.
///
/// The span may include a trailing coercion target (`"hi"::String<64>`, §1b);
/// the decoder stops at the literal's closing `"`, so that is not part of the
/// bytes. The lexer already validated escapes, so a failure here is defensive.
pub(super) fn read_str(src: &str, span: Span) -> Result<String, LowerError> {
    let text = src
        .get(span.start.0 as usize..span.end.0 as usize)
        .ok_or(LowerError::StrLiteral(span))?
        .trim();
    ck_hir::decode_str_literal(text).ok_or(LowerError::StrLiteral(span))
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
