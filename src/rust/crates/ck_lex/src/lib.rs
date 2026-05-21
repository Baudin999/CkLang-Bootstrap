#![forbid(unsafe_code)]

//! Hand-rolled, single-pass lexer. Per `docs/impl/02-lexer.md`.
//!
//! Slice 1 emits: whitespace, newlines, ASCII identifiers, decimal integer
//! literals, and the punctuation/operator tokens. Comments, string and char
//! literals, full keyword recognition, floats, and full XID identifiers land
//! in subsequent slices. Bytes outside the slice-1 scope produce
//! `SyntaxKind::Error` tokens with an attached `Diagnostic`.

use ck_diag::Diagnostic;
use ck_span::{BytePos, FileId, Span};

/// Every distinguishable token in the language. One enum, one kind per
/// distinguishable thing. Identifier text and literal values are not stored
/// on the token; consumers re-slice the source via the token's `span`.
///
/// Variants that slice 1 does not yet emit are still listed: keeping them in
/// the enum from day 1 is cheaper than adding them later and lets the parser
/// reference them without a placeholder layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyntaxKind {
    // -- Path / access punctuation --
    /// `::`
    Colon2,
    /// `.`
    Dot,
    /// `<`
    LAngle,
    /// `>`
    RAngle,
    /// `[`
    LBracket,
    /// `]`
    RBracket,

    // -- Delimiters --
    LParen,
    RParen,
    LBrace,
    RBrace,

    // -- Separators --
    Comma,
    Semicolon,
    /// `:`
    Colon,

    // -- Operators --
    Eq,
    EqEq,
    BangEq,
    LAngleEq,
    RAngleEq,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    /// `->`
    Arrow,
    /// `=>`
    FatArrow,
    /// `..`
    DotDot,

    // -- Boolean keywords (recognized in slice 2+) --
    And,
    Or,
    Not,
    Is,
    IsNot,

    // -- Reserved keywords (recognized in slice 2+) --
    Actor,
    Assert,
    Catch,
    Const,
    Data,
    Defer,
    Effect,
    Fn,
    Impl,
    Match,
    Mod,
    Provides,
    Record,
    Return,
    Spawn,
    State,
    Test,
    Trait,
    Uses,
    Where,
    When,
    With,

    // -- Identifiers --
    Ident,

    // -- Literals --
    IntLit,
    FloatLit,
    StringLit,
    CharLit,
    TrueKw,
    FalseKw,

    // -- Wildcard --
    /// `_`
    Underscore,

    // -- Trivia --
    Whitespace,
    Newline,
    LineComment,
    BlockComment,
    DocComment,

    // -- Error / sentinel --
    Error,
    Eof,
}

/// A lex token. Kind + span only; identifier text and literal values are
/// re-sliced from the source via `span` when needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: SyntaxKind,
    pub span: Span,
}

/// Result of lexing a single source file: the token stream and any
/// diagnostics produced along the way. The stream always ends with a
/// trailing `Eof` token whose span is empty at the end of the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexOutput {
    pub tokens: Vec<Token>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Tokenize `src` belonging to `file`. Never fatally fails: invalid bytes
/// become `SyntaxKind::Error` tokens with an attached diagnostic, and the
/// lexer continues past them.
///
/// # Panics
/// Never. `u32` capacity overflow on files larger than ~4 GiB clamps the
/// reported positions at `u32::MAX` rather than panicking.
#[must_use]
pub fn lex(file: FileId, src: &str) -> LexOutput {
    Lexer::new(file, src).run()
}

/// Render a lex output deterministically for snapshot / `.cktest` goldens.
///
/// One line per token. Format: `  [<start>..<end>]   <Kind:14>` followed by
/// the source slice in Rust debug-string form (`"foo"`, `" "`, `"\n"`) for
/// non-empty spans. Eof and other zero-width tokens omit the text excerpt.
/// Output is byte-stable; consumers (notably `ck_cktest::render`) build
/// `# expected: tokens` sections by concatenating this against per-page
/// headers.
#[must_use]
pub fn render_tokens(out: &LexOutput, src: &str) -> String {
    use std::fmt::Write as _;
    let mut buf = String::new();
    for token in &out.tokens {
        // Pad the Kind column to width 14 only when a text excerpt follows;
        // padding before EOL would leave trailing whitespace that editors
        // strip and `.cktest` goldens would break on.
        let _ = write!(buf, "  [{}..{}]   ", token.span.start.0, token.span.end.0);
        let kind = format!("{:?}", token.kind);
        if token.span.is_empty() {
            let _ = writeln!(buf, "{kind}");
        } else {
            let start = token.span.start.to_usize();
            let end = token.span.end.to_usize();
            let excerpt = &src[start..end];
            let _ = writeln!(buf, "{kind:<14}{excerpt:?}");
        }
    }
    buf
}

struct Lexer<'src> {
    file: FileId,
    src: &'src [u8],
    pos: usize,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
}

impl<'src> Lexer<'src> {
    fn new(file: FileId, src: &'src str) -> Self {
        Self {
            file,
            src: src.as_bytes(),
            pos: 0,
            tokens: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    fn run(mut self) -> LexOutput {
        while self.pos < self.src.len() {
            self.next_token();
        }
        let eof_pos = clamp_to_u32(self.pos);
        self.tokens.push(Token {
            kind: SyntaxKind::Eof,
            span: Span::new(self.file, BytePos(eof_pos), BytePos(eof_pos)),
        });
        LexOutput {
            tokens: self.tokens,
            diagnostics: self.diagnostics,
        }
    }

    fn next_token(&mut self) {
        let start = self.pos;
        let byte = self.src[self.pos];
        let kind = match byte {
            b' ' | b'\t' => self.scan_horizontal_whitespace(),
            b'\n' => self.scan_newline_lf(),
            b'\r' => self.scan_newline_cr(),
            b'0'..=b'9' => self.scan_int_lit(),
            b'_' => self.scan_underscore_or_ident(),
            b'a'..=b'z' | b'A'..=b'Z' => self.scan_ident(),
            _ => self.scan_punct_or_error(),
        };
        let end = self.pos;
        let span = Span::new(
            self.file,
            BytePos(clamp_to_u32(start)),
            BytePos(clamp_to_u32(end)),
        );
        self.tokens.push(Token { kind, span });
    }

    fn scan_horizontal_whitespace(&mut self) -> SyntaxKind {
        while self.pos < self.src.len() && matches!(self.src[self.pos], b' ' | b'\t') {
            self.pos += 1;
        }
        SyntaxKind::Whitespace
    }

    fn scan_newline_lf(&mut self) -> SyntaxKind {
        self.pos += 1;
        SyntaxKind::Newline
    }

    fn scan_newline_cr(&mut self) -> SyntaxKind {
        self.pos += 1;
        if self.pos < self.src.len() && self.src[self.pos] == b'\n' {
            self.pos += 1;
        }
        SyntaxKind::Newline
    }

    fn scan_int_lit(&mut self) -> SyntaxKind {
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        SyntaxKind::IntLit
    }

    fn scan_underscore_or_ident(&mut self) -> SyntaxKind {
        let start = self.pos;
        self.pos += 1;
        while self.pos < self.src.len() && is_ident_continue(self.src[self.pos]) {
            self.pos += 1;
        }
        if self.pos - start == 1 {
            SyntaxKind::Underscore
        } else {
            SyntaxKind::Ident
        }
    }

    fn scan_ident(&mut self) -> SyntaxKind {
        self.pos += 1;
        while self.pos < self.src.len() && is_ident_continue(self.src[self.pos]) {
            self.pos += 1;
        }
        SyntaxKind::Ident
    }

    fn scan_punct_or_error(&mut self) -> SyntaxKind {
        let b = self.src[self.pos];
        let peek = self.src.get(self.pos + 1).copied();
        let (kind, width) = match (b, peek) {
            (b':', Some(b':')) => (SyntaxKind::Colon2, 2),
            (b':', _) => (SyntaxKind::Colon, 1),
            (b'.', Some(b'.')) => (SyntaxKind::DotDot, 2),
            (b'.', _) => (SyntaxKind::Dot, 1),
            (b'=', Some(b'=')) => (SyntaxKind::EqEq, 2),
            (b'=', Some(b'>')) => (SyntaxKind::FatArrow, 2),
            (b'=', _) => (SyntaxKind::Eq, 1),
            (b'!', Some(b'=')) => (SyntaxKind::BangEq, 2),
            (b'<', Some(b'=')) => (SyntaxKind::LAngleEq, 2),
            (b'<', _) => (SyntaxKind::LAngle, 1),
            (b'>', Some(b'=')) => (SyntaxKind::RAngleEq, 2),
            (b'>', _) => (SyntaxKind::RAngle, 1),
            (b'-', Some(b'>')) => (SyntaxKind::Arrow, 2),
            (b'-', _) => (SyntaxKind::Minus, 1),
            (b'+', _) => (SyntaxKind::Plus, 1),
            (b'*', _) => (SyntaxKind::Star, 1),
            (b'/', _) => (SyntaxKind::Slash, 1),
            (b'%', _) => (SyntaxKind::Percent, 1),
            (b'(', _) => (SyntaxKind::LParen, 1),
            (b')', _) => (SyntaxKind::RParen, 1),
            (b'{', _) => (SyntaxKind::LBrace, 1),
            (b'}', _) => (SyntaxKind::RBrace, 1),
            (b'[', _) => (SyntaxKind::LBracket, 1),
            (b']', _) => (SyntaxKind::RBracket, 1),
            (b',', _) => (SyntaxKind::Comma, 1),
            (b';', _) => (SyntaxKind::Semicolon, 1),
            _ => return self.scan_unknown_byte(),
        };
        self.pos += width;
        kind
    }

    fn scan_unknown_byte(&mut self) -> SyntaxKind {
        let start = self.pos;
        let width = utf8_codepoint_width(self.src[self.pos])
            .min(self.src.len() - self.pos)
            .max(1);
        self.pos += width;
        let span = Span::new(
            self.file,
            BytePos(clamp_to_u32(start)),
            BytePos(clamp_to_u32(self.pos)),
        );
        // The offending bytes are re-sliced via `span` for the message;
        // for non-ASCII inputs we report the first byte as a `\xNN` escape
        // so the message stays single-line and ASCII-safe.
        let message = describe_unknown(&self.src[start..self.pos]);
        self.diagnostics
            .push(Diagnostic::error("E0001", message, span));
        SyntaxKind::Error
    }
}

const fn is_ident_continue(b: u8) -> bool {
    matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')
}

const fn utf8_codepoint_width(lead: u8) -> usize {
    if lead < 0xC0 {
        1
    } else if lead < 0xE0 {
        2
    } else if lead < 0xF0 {
        3
    } else {
        4
    }
}

fn clamp_to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn describe_unknown(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    if bytes.len() == 1 && bytes[0].is_ascii() && !bytes[0].is_ascii_control() {
        format!("unrecognized character `{}`", bytes[0] as char)
    } else {
        let mut hex = String::new();
        for b in bytes {
            // Writing to a `String` is infallible; the `Result` is dropped.
            let _ = write!(hex, "\\x{b:02X}");
        }
        format!("unrecognized byte sequence `{hex}`")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<SyntaxKind> {
        lex(FileId(0), src).tokens.iter().map(|t| t.kind).collect()
    }

    fn spans(src: &str) -> Vec<(u32, u32)> {
        lex(FileId(0), src)
            .tokens
            .iter()
            .map(|t| (t.span.start.0, t.span.end.0))
            .collect()
    }

    #[test]
    fn empty_input_just_eof() {
        assert_eq!(kinds(""), vec![SyntaxKind::Eof]);
    }

    #[test]
    fn ascii_identifier() {
        assert_eq!(kinds("foo"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
    }

    #[test]
    fn ident_with_digits_and_underscores() {
        assert_eq!(
            kinds("hello_world_42"),
            vec![SyntaxKind::Ident, SyntaxKind::Eof]
        );
    }

    #[test]
    fn underscore_alone_is_wildcard() {
        assert_eq!(kinds("_"), vec![SyntaxKind::Underscore, SyntaxKind::Eof]);
    }

    #[test]
    fn underscore_prefix_is_ident_not_wildcard() {
        assert_eq!(kinds("_x"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
    }

    #[test]
    fn decimal_integer() {
        assert_eq!(kinds("42"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    }

    #[test]
    fn long_decimal() {
        assert_eq!(kinds("1000000"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    }

    #[test]
    fn horizontal_whitespace_runs_together() {
        assert_eq!(
            kinds("  \t  "),
            vec![SyntaxKind::Whitespace, SyntaxKind::Eof]
        );
    }

    #[test]
    fn newline_lf_is_one_token() {
        assert_eq!(kinds("\n"), vec![SyntaxKind::Newline, SyntaxKind::Eof]);
    }

    #[test]
    fn newline_crlf_is_one_token() {
        assert_eq!(kinds("\r\n"), vec![SyntaxKind::Newline, SyntaxKind::Eof]);
    }

    #[test]
    fn punctuation_basics() {
        assert_eq!(
            kinds("(){}[],;:"),
            vec![
                SyntaxKind::LParen,
                SyntaxKind::RParen,
                SyntaxKind::LBrace,
                SyntaxKind::RBrace,
                SyntaxKind::LBracket,
                SyntaxKind::RBracket,
                SyntaxKind::Comma,
                SyntaxKind::Semicolon,
                SyntaxKind::Colon,
                SyntaxKind::Eof,
            ]
        );
    }

    #[test]
    fn double_colon_vs_colon() {
        assert_eq!(kinds("::"), vec![SyntaxKind::Colon2, SyntaxKind::Eof]);
        assert_eq!(kinds(":"), vec![SyntaxKind::Colon, SyntaxKind::Eof]);
    }

    #[test]
    fn dot_and_dotdot() {
        assert_eq!(kinds(".."), vec![SyntaxKind::DotDot, SyntaxKind::Eof]);
        assert_eq!(kinds("."), vec![SyntaxKind::Dot, SyntaxKind::Eof]);
    }

    #[test]
    fn eq_eqeq_fatarrow() {
        assert_eq!(kinds("="), vec![SyntaxKind::Eq, SyntaxKind::Eof]);
        assert_eq!(kinds("=="), vec![SyntaxKind::EqEq, SyntaxKind::Eof]);
        assert_eq!(kinds("=>"), vec![SyntaxKind::FatArrow, SyntaxKind::Eof]);
    }

    #[test]
    fn arrow_vs_minus() {
        assert_eq!(kinds("->"), vec![SyntaxKind::Arrow, SyntaxKind::Eof]);
        assert_eq!(kinds("-"), vec![SyntaxKind::Minus, SyntaxKind::Eof]);
    }

    #[test]
    fn comparators() {
        assert_eq!(kinds("<"), vec![SyntaxKind::LAngle, SyntaxKind::Eof]);
        assert_eq!(kinds("<="), vec![SyntaxKind::LAngleEq, SyntaxKind::Eof]);
        assert_eq!(kinds(">"), vec![SyntaxKind::RAngle, SyntaxKind::Eof]);
        assert_eq!(kinds(">="), vec![SyntaxKind::RAngleEq, SyntaxKind::Eof]);
        assert_eq!(kinds("!="), vec![SyntaxKind::BangEq, SyntaxKind::Eof]);
    }

    #[test]
    fn arithmetic_operators() {
        assert_eq!(
            kinds("+-*/%"),
            vec![
                SyntaxKind::Plus,
                SyntaxKind::Minus,
                SyntaxKind::Star,
                SyntaxKind::Slash,
                SyntaxKind::Percent,
                SyntaxKind::Eof,
            ]
        );
    }

    #[test]
    fn unknown_byte_produces_error_token_and_diagnostic() {
        let out = lex(FileId(0), "@");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.tokens[1].kind, SyntaxKind::Eof);
        assert_eq!(out.tokens[0].span.start, BytePos(0));
        assert_eq!(out.tokens[0].span.end, BytePos(1));
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0001");
    }

    #[test]
    fn unknown_byte_does_not_halt_lexer() {
        assert_eq!(
            kinds("foo @ bar"),
            vec![
                SyntaxKind::Ident,
                SyntaxKind::Whitespace,
                SyntaxKind::Error,
                SyntaxKind::Whitespace,
                SyntaxKind::Ident,
                SyntaxKind::Eof,
            ]
        );
    }

    #[test]
    fn spans_are_byte_offsets() {
        assert_eq!(spans("ab cd"), vec![(0, 2), (2, 3), (3, 5), (5, 5)]);
    }

    #[test]
    fn multibyte_non_ascii_advances_one_codepoint() {
        let out = lex(FileId(0), "é");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.tokens[0].span.end.0, 2);
        assert_eq!(out.tokens[1].kind, SyntaxKind::Eof);
        assert_eq!(out.diagnostics.len(), 1);
    }

    #[test]
    fn eof_span_is_empty_at_end() {
        let out = lex(FileId(0), "abc");
        let eof = out.tokens.last().copied().expect("at least one token");
        assert_eq!(eof.kind, SyntaxKind::Eof);
        assert!(eof.span.is_empty());
        assert_eq!(eof.span.start, BytePos(3));
    }

    #[test]
    fn render_tokens_basic_shapes() {
        let src = "foo + 42";
        let out = lex(FileId(0), src);
        let rendered = render_tokens(&out, src);
        assert_eq!(
            rendered,
            concat!(
                "  [0..3]   Ident         \"foo\"\n",
                "  [3..4]   Whitespace    \" \"\n",
                "  [4..5]   Plus          \"+\"\n",
                "  [5..6]   Whitespace    \" \"\n",
                "  [6..8]   IntLit        \"42\"\n",
                "  [8..8]   Eof\n",
            )
        );
    }

    #[test]
    fn render_tokens_escapes_newlines() {
        let src = "x\n";
        let out = lex(FileId(0), src);
        let rendered = render_tokens(&out, src);
        assert_eq!(
            rendered,
            concat!(
                "  [0..1]   Ident         \"x\"\n",
                "  [1..2]   Newline       \"\\n\"\n",
                "  [2..2]   Eof\n",
            )
        );
    }

    #[test]
    fn render_tokens_includes_error_token_text() {
        let src = "@";
        let out = lex(FileId(0), src);
        let rendered = render_tokens(&out, src);
        assert_eq!(
            rendered,
            concat!("  [0..1]   Error         \"@\"\n", "  [1..1]   Eof\n",)
        );
    }

    #[test]
    fn render_tokens_empty_input_is_just_eof() {
        let out = lex(FileId(0), "");
        let rendered = render_tokens(&out, "");
        assert_eq!(rendered, "  [0..0]   Eof\n");
    }
}
