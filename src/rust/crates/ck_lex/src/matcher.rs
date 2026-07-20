//! The **exotic-literal capability** (`plan_literals` §5): the trait the lexer
//! is *handed* so a `newtype`'s claimed literal (`#12121200`, `2026-07-20`)
//! becomes one token, plus the value types that flow across the seam.
//!
//! `ck_lex` deliberately does **not** depend on `ck_types` / `ck_driver`: the
//! matcher flows the other way as a trait object, so all marker / type content
//! stays in CkLang (`plan_literals` §0 — content in CkLang, a generic engine in
//! Rust). Split out of `lib.rs` to hold that file under its R3 cap.

use ck_span::Span;

/// One `TypedLit` token the lexer emitted, span-keyed to the opaque claim index
/// the [`LiteralMatcher`] returned. The lexer holds no type or marker knowledge;
/// the claim indexes the driver's settled `LiteralClaims` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypedLiteral {
    pub span: Span,
    pub claim: u32,
}

/// A claimed exotic literal the injected matcher recognized at a source offset:
/// the byte length of the matched lexeme (from the queried start) and the opaque
/// claim index. Returned by [`LiteralMatcher::try_match`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiteralMatch {
    /// Byte length of the matched lexeme, from the queried start offset. Must be
    /// `> 0`; a zero-length match is ignored (the lexer would not advance).
    pub len: usize,
    /// Opaque claim index into the caller's settled `LiteralClaims` table.
    pub claim: u32,
}

/// The capability the lexer is **handed** so exotic-literal content stays in
/// CkLang (`plan_literals` §0). The driver implements it over the settled
/// `LiteralClaims` table plus the bounded-evaluator matcher; `ck_lex` stays a
/// generic, content-free engine that knows no marker glyph or type name and only
/// asks, at each token boundary, "does a claimed literal start here?".
pub trait LiteralMatcher {
    /// Try to match a claimed literal beginning at byte offset `start` in `src`.
    /// `None` if no claim triggers there — the overwhelmingly common case, so an
    /// implementation cheaply pre-filters on the marker set before any scan.
    fn try_match(&self, src: &str, start: usize) -> Option<LiteralMatch>;
}
