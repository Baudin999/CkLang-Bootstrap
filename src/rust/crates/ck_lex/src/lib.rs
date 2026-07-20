#![forbid(unsafe_code)]

//! Hand-rolled, single-pass lexer. Per `docs/impl/02-lexer.md`, which is the
//! canonical scope reference (identifiers, comments, the keyword table,
//! numeric/string/char literals, and the punctuation/operator glyphs).
//!
//! Bytes outside the implemented scope produce `SyntaxKind::Error` tokens
//! with an attached `Diagnostic`. The lexer never fatally fails.
//!
//! Lexer-level diagnostic codes:
//!
//! | Code  | Meaning                                                       |
//! |-------|---------------------------------------------------------------|
//! | E0001 | unrecognized character                                        |
//! | E0002 | unterminated block comment                                    |
//! | E0003 | unterminated string literal                                   |
//! | E0004 | unrecognized escape sequence                                  |
//! | E0005 | unterminated character literal                                |
//! | E0006 | empty character literal                                       |
//! | E0007 | multi-character character literal                             |
//! | E0008 | extended numeric literal not yet supported (suffix, exponent) |
//! | E0011 | malformed numeric literal                                     |
//!
//! Codes are stable contract; see `docs/impl/02-lexer.md` for the canonical
//! table.

use ck_diag::Diagnostic;
use ck_span::{BytePos, FileId, Span};

mod keywords;
mod matcher;
mod numeric;
mod render;
mod syntax_kind;
mod token;
pub use matcher::{LiteralMatch, LiteralMatcher, TypedLiteral};
pub use render::render_tokens;
pub use syntax_kind::SyntaxKind;
pub use token::Token;

use keywords::keyword_lookup;

/// Result of lexing a single source file: the token stream and any
/// diagnostics produced along the way. The stream always ends with a
/// trailing `Eof` token whose span is empty at the end of the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexOutput {
    pub tokens: Vec<Token>,
    pub diagnostics: Vec<Diagnostic>,
    /// The exotic literals an injected [`LiteralMatcher`] claimed, span-keyed to
    /// their claim (`plan_literals` §5). Empty on the content-free [`lex`] path;
    /// kept OUT of the token stream so tokens stay lean.
    pub typed_literals: Vec<TypedLiteral>,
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
    Lexer::new(file, src, None).run()
}

/// Tokenize `src` with an injected [`LiteralMatcher`] consulted at every token
/// boundary, so a claimed **exotic literal** (`#12121200`; `plan_literals` §5)
/// becomes one [`SyntaxKind::TypedLit`] token plus a
/// [`LexOutput::typed_literals`] side-record. Identical to [`lex`] wherever the
/// matcher returns `None`, so a source with no exotic literal tokenizes the same.
///
/// # Panics
/// Never; the same clamp guarantee as [`lex`].
#[must_use]
pub fn lex_with_matcher(file: FileId, src: &str, matcher: &dyn LiteralMatcher) -> LexOutput {
    Lexer::new(file, src, Some(matcher)).run()
}

struct Lexer<'src> {
    file: FileId,
    /// The source as text — needed to hand a `&str` to the [`LiteralMatcher`].
    text: &'src str,
    src: &'src [u8],
    pos: usize,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
    /// The injected exotic-literal capability, consulted at each token boundary
    /// (`None` on the content-free [`lex`] path).
    matcher: Option<&'src dyn LiteralMatcher>,
    typed_literals: Vec<TypedLiteral>,
}

impl<'src> Lexer<'src> {
    fn new(file: FileId, src: &'src str, matcher: Option<&'src dyn LiteralMatcher>) -> Self {
        Self {
            file,
            text: src,
            src: src.as_bytes(),
            pos: 0,
            tokens: Vec::new(),
            diagnostics: Vec::new(),
            matcher,
            typed_literals: Vec::new(),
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
            typed_literals: self.typed_literals,
        }
    }

    fn next_token(&mut self) {
        // Exotic-literal dispatch (`plan_literals` §5): before ordinary scanning,
        // a claimed literal emits ONE `TypedLit` token (naming no type) + a
        // span-keyed side-record. Content-free — the matcher owns all content.
        if let Some(claimed) = self.try_typed_literal() {
            let start = self.pos;
            self.pos += claimed.len;
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            self.typed_literals.push(TypedLiteral {
                span,
                claim: claimed.claim,
            });
            self.tokens.push(Token {
                kind: SyntaxKind::TypedLit,
                span,
            });
            return;
        }
        let start = self.pos;
        let byte = self.src[self.pos];
        let kind = match byte {
            b' ' | b'\t' => self.scan_horizontal_whitespace(),
            b'\n' => self.scan_newline_lf(),
            b'\r' => self.scan_newline_cr(),
            b'/' => self.scan_slash_or_comment(start),
            b'"' if self.at_triple_quote() => self.scan_prose_block(start),
            b'"' => self.scan_string_lit(start),
            b'`' => self.scan_pattern_lit(start),
            b'\'' => self.scan_char_lit(start),
            b'0'..=b'9' => self.scan_number_lit(start),
            b'_' => self.scan_underscore_or_ident(),
            b'a'..=b'z' | b'A'..=b'Z' => self.scan_ident_or_keyword(start),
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

    /// Ask the injected [`LiteralMatcher`] whether a claimed exotic literal
    /// starts at the cursor, accepting only a well-formed match (positive length
    /// that stays within the source — an over-reporting matcher is rejected).
    fn try_typed_literal(&self) -> Option<LiteralMatch> {
        let m = self.matcher?.try_match(self.text, self.pos)?;
        (m.len > 0 && self.pos + m.len <= self.src.len()).then_some(m)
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

    fn scan_underscore_or_ident(&mut self) -> SyntaxKind {
        let start = self.pos;
        self.pos += 1;
        while self.pos < self.src.len() && is_ident_continue(self.src[self.pos]) {
            self.pos += 1;
        }
        if self.pos - start == 1 {
            SyntaxKind::Underscore
        } else {
            // An ident starting with `_` cannot be a keyword (the keyword
            // table contains no leading-underscore entries).
            SyntaxKind::Ident
        }
    }

    fn scan_ident_or_keyword(&mut self, start: usize) -> SyntaxKind {
        self.pos += 1;
        while self.pos < self.src.len() && is_ident_continue(self.src[self.pos]) {
            self.pos += 1;
        }
        let text = &self.src[start..self.pos];
        keyword_lookup(text).unwrap_or(SyntaxKind::Ident)
    }

    /// Slash dispatch: `//` line comment, `/* */` block comment, `///` doc
    /// comment, otherwise `/` operator. `////` is a line comment (the
    /// doc-comment rule requires exactly three slashes followed by a
    /// non-slash byte, mirroring C# and Rust).
    fn scan_slash_or_comment(&mut self, start: usize) -> SyntaxKind {
        match (self.src.get(self.pos + 1), self.src.get(self.pos + 2)) {
            (Some(b'/'), Some(b'/')) if self.src.get(self.pos + 3).copied() != Some(b'/') => {
                self.scan_doc_comment()
            }
            (Some(b'/'), _) => self.scan_line_comment(),
            (Some(b'*'), _) => self.scan_block_comment(start),
            _ => {
                self.pos += 1;
                SyntaxKind::Slash
            }
        }
    }

    fn scan_line_comment(&mut self) -> SyntaxKind {
        self.pos += 2; // consume `//`
        while self.pos < self.src.len() && self.src[self.pos] != b'\n' {
            self.pos += 1;
        }
        SyntaxKind::LineComment
    }

    fn scan_doc_comment(&mut self) -> SyntaxKind {
        self.pos += 3; // consume `///`
        while self.pos < self.src.len() && self.src[self.pos] != b'\n' {
            self.pos += 1;
        }
        SyntaxKind::DocComment
    }

    fn scan_block_comment(&mut self, start: usize) -> SyntaxKind {
        self.pos += 2; // consume `/*`
        while self.pos < self.src.len() {
            if self.src[self.pos] == b'*' && self.src.get(self.pos + 1).copied() == Some(b'/') {
                self.pos += 2;
                return SyntaxKind::BlockComment;
            }
            self.pos += 1;
        }
        // Reached EOF without `*/` — emit one Error token covering the
        // whole offending region; parser sees the recovery boundary at EOF.
        self.push_lit_diag("E0002", "unterminated block comment", start);
        SyntaxKind::Error
    }

    /// Consume `digit (digit | '_' digit)*` of decimal digits. Caller
    /// guarantees `self.src[self.pos]` is an ASCII digit. On success `pos`
    /// advances past the run; on failure it stops AT the offending
    /// underscore so the caller can sweep up the rest of the literal for
    /// the diagnostic span.
    fn consume_dec_digit_run(&mut self) -> Result<(), &'static str> {
        self.pos += 1; // consume the leading digit
        loop {
            if self.pos >= self.src.len() {
                return Ok(());
            }
            let b = self.src[self.pos];
            if b.is_ascii_digit() {
                self.pos += 1;
                continue;
            }
            if b == b'_' {
                if self.pos + 1 < self.src.len() && self.src[self.pos + 1].is_ascii_digit() {
                    self.pos += 2;
                    continue;
                }
                return Err(
                    if self.pos + 1 < self.src.len() && self.src[self.pos + 1] == b'_' {
                        "consecutive underscores are not allowed"
                    } else {
                        "cannot end with an underscore separator"
                    },
                );
            }
            return Ok(());
        }
    }

    fn sweep_to_literal_end(&mut self) {
        while self.pos < self.src.len() && is_ident_continue(self.src[self.pos]) {
            self.pos += 1;
        }
    }

    /// Whether the cursor (known to be on `"`) opens or closes a `"""`
    /// triple-quote, as opposed to a `"`/`""` string literal.
    fn at_triple_quote(&self) -> bool {
        self.src.len() - self.pos >= 3
            && self.src[self.pos + 1] == b'"'
            && self.src[self.pos + 2] == b'"'
    }

    /// `"""…"""` module prose ([modules.md](../../../../docs/modules.md)): a
    /// multi-line, content-opaque block closed by the next `"""`, lexed to one
    /// [`SyntaxKind::ProseBlock`] (trivia at parse level). EOF before the close
    /// is unterminated — the same **E0003** a `"..."` string raises.
    fn scan_prose_block(&mut self, start: usize) -> SyntaxKind {
        self.pos += 3; // consume the opening `"""`
        loop {
            if self.pos >= self.src.len() {
                self.push_lit_diag("E0003", "unterminated module prose block", start);
                return SyntaxKind::Error;
            }
            if self.src[self.pos] == b'"' && self.at_triple_quote() {
                self.pos += 3; // consume the closing `"""`
                return SyntaxKind::ProseBlock;
            }
            self.pos += 1;
        }
    }

    /// `"..."` string. Conservative escape table: `\\`, `\"`, `\n`, `\t`,
    /// `\r`, `\0`. A raw newline or EOF before the closing `"` is an
    /// unterminated string (E0003); any other backslash sequence is an
    /// unrecognized escape (E0004). Both produce a single Error token
    /// covering the whole malformed literal. Multiple escape errors in
    /// one string emit multiple diagnostics under one Error token.
    fn scan_string_lit(&mut self, start: usize) -> SyntaxKind {
        self.pos += 1; // consume opening `"`
        let mut had_error = false;
        loop {
            if self.pos >= self.src.len() {
                self.push_lit_diag("E0003", "unterminated string literal", start);
                return SyntaxKind::Error;
            }
            let b = self.src[self.pos];
            match b {
                b'"' => {
                    self.pos += 1;
                    return if had_error {
                        SyntaxKind::Error
                    } else {
                        SyntaxKind::StringLit
                    };
                }
                b'\n' | b'\r' => {
                    // v0 disallows raw newlines in `"..."`; recover at the
                    // newline so the rest of the file still tokenizes.
                    self.push_lit_diag("E0003", "unterminated string literal", start);
                    return SyntaxKind::Error;
                }
                b'\\' => {
                    if !self.consume_string_escape(StringKind::DoubleQuoted) {
                        had_error = true;
                    }
                }
                _ => {
                    self.pos += 1;
                }
            }
        }
    }

    /// `` `…` `` pattern literal (`plan_literals` §3): an opaque, raw quoted span
    /// (NO escapes) — the lexer knows nothing about the DSL inside (slice 8's
    /// engine parses it). Scans raw to the next `` ` ``; EOF or a raw newline
    /// before the close is the same **E0003** family a `"..."` string uses.
    fn scan_pattern_lit(&mut self, start: usize) -> SyntaxKind {
        self.pos += 1; // consume opening backtick
        loop {
            // EOF or a raw newline before the close is unterminated (single-line,
            // like a string), recovering so the rest of the file tokenizes.
            if self.pos >= self.src.len() || matches!(self.src[self.pos], b'\n' | b'\r') {
                self.push_lit_diag("E0003", "unterminated pattern literal", start);
                return SyntaxKind::Error;
            }
            if self.src[self.pos] == b'`' {
                self.pos += 1; // consume the closing backtick
                return SyntaxKind::PatternLit;
            }
            self.pos += 1;
        }
    }

    /// `'x'` char. Escape table mirrors strings, plus `\'`. Empty `''` is
    /// E0006; more than one character between the quotes (e.g. `'ab'`) is
    /// E0007; unterminated is E0005.
    fn scan_char_lit(&mut self, start: usize) -> SyntaxKind {
        self.pos += 1; // consume opening `'`
        if self.pos >= self.src.len() {
            self.push_lit_diag("E0005", "unterminated character literal", start);
            return SyntaxKind::Error;
        }
        if self.src[self.pos] == b'\'' {
            self.pos += 1;
            self.push_lit_diag("E0006", "empty character literal", start);
            return SyntaxKind::Error;
        }

        let Some(had_error) = self.consume_one_logical_char() else {
            self.push_lit_diag("E0005", "unterminated character literal", start);
            return SyntaxKind::Error;
        };

        // After one logical char, the next byte must be the closing quote.
        if self.pos >= self.src.len() {
            self.push_lit_diag("E0005", "unterminated character literal", start);
            return SyntaxKind::Error;
        }
        if self.src[self.pos] == b'\'' {
            self.pos += 1;
            return if had_error {
                SyntaxKind::Error
            } else {
                SyntaxKind::CharLit
            };
        }

        // Anything else means there's a second character before the close —
        // a multi-character literal. Sweep until the closing quote (or
        // newline / EOF) so the next token tokenizes cleanly.
        self.sweep_to_char_close();
        if self.pos < self.src.len() && self.src[self.pos] == b'\'' {
            self.pos += 1;
            self.push_lit_diag(
                "E0007",
                "character literal must contain exactly one character",
                start,
            );
            return SyntaxKind::Error;
        }
        self.push_lit_diag("E0005", "unterminated character literal", start);
        SyntaxKind::Error
    }

    /// Consume one logical char inside `'...'` (an escape sequence or
    /// one UTF-8 codepoint). `Some(had_escape_error)` on success;
    /// `None` if a raw newline / EOF was hit first — caller pushes E0005.
    fn consume_one_logical_char(&mut self) -> Option<bool> {
        match self.src[self.pos] {
            b'\n' | b'\r' => None,
            b'\\' => {
                let ok = self.consume_string_escape(StringKind::SingleQuoted);
                Some(!ok)
            }
            lead => {
                let width = utf8_codepoint_width(lead)
                    .min(self.src.len() - self.pos)
                    .max(1);
                self.pos += width;
                Some(false)
            }
        }
    }

    /// Recovery sweep for a multi-character literal: advance past the
    /// `'`, newline, or EOF, treating `\X` as one unit so a trailing
    /// `\'` doesn't close the literal early. Pure cursor advance.
    fn sweep_to_char_close(&mut self) {
        while self.pos < self.src.len()
            && self.src[self.pos] != b'\''
            && self.src[self.pos] != b'\n'
            && self.src[self.pos] != b'\r'
        {
            if self.src[self.pos] == b'\\' && self.pos + 1 < self.src.len() {
                self.pos += 2;
            } else {
                self.pos += 1;
            }
        }
    }

    /// Consume one `\X` escape from the current position (positioned at the
    /// backslash). Returns `true` if the escape was recognized, `false` if
    /// not (a diagnostic is pushed in that case but scanning continues so
    /// the rest of the literal can still produce useful output).
    fn consume_string_escape(&mut self, ctx: StringKind) -> bool {
        let esc_start = self.pos;
        self.pos += 1; // consume `\`
        if self.pos >= self.src.len() {
            // The literal scanner's outer loop will detect the unterminated
            // state on the next iteration; we just stop here.
            return false;
        }
        let next = self.src[self.pos];
        let ok = match next {
            b'\\' | b'n' | b't' | b'r' | b'0' => true,
            b'"' => matches!(ctx, StringKind::DoubleQuoted),
            b'\'' => matches!(ctx, StringKind::SingleQuoted),
            _ => false,
        };
        self.pos += 1;
        if !ok {
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(esc_start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            let preview = String::from_utf8_lossy(&self.src[esc_start..self.pos]);
            self.diagnostics.push(Diagnostic::error(
                "E0004",
                format!("unrecognized escape sequence `{preview}`"),
                span,
            ));
        }
        ok
    }

    /// Push a diagnostic spanning `start..self.pos`. Shared by all
    /// scanners whose error message is the literal/comment region itself.
    fn push_lit_diag(&mut self, code: &'static str, message: impl Into<String>, start: usize) {
        let span = Span::new(
            self.file,
            BytePos(clamp_to_u32(start)),
            BytePos(clamp_to_u32(self.pos)),
        );
        self.diagnostics
            .push(Diagnostic::error(code, message, span));
    }

    fn scan_punct_or_error(&mut self) -> SyntaxKind {
        let b = self.src[self.pos];
        let peek = self.src.get(self.pos + 1).copied();
        let peek2 = self.src.get(self.pos + 2).copied();
        let (kind, width) = match (b, peek) {
            (b':', Some(b':')) => (SyntaxKind::Colon2, 2),
            (b':', _) => (SyntaxKind::Colon, 1),
            // Maximal munch: `..=` must precede `..`. Slice 23.
            (b'.', Some(b'.')) if peek2 == Some(b'=') => (SyntaxKind::DotDotEq, 3),
            (b'.', Some(b'.')) => (SyntaxKind::DotDot, 2),
            (b'.', _) => (SyntaxKind::Dot, 1),
            (b'=', Some(b'=')) => (SyntaxKind::EqEq, 2),
            (b'=', Some(b'>')) => (SyntaxKind::FatArrow, 2),
            (b'=', _) => (SyntaxKind::Eq, 1),
            (b'!', Some(b'=')) => (SyntaxKind::BangEq, 2),
            (b'!', _) => (SyntaxKind::Bang, 1), // maximal munch: `!=` above wins
            // Operator glyphs: maximal munch matches the longer run first
            // (`&&` before `&`, `<<`/`>>`/`++` before `<`/`>`/`+`). The lexer
            // attaches no meaning — `Operators.ck` owns fixity/precedence (B1).
            (b'&', Some(b'&')) => (SyntaxKind::AmpAmp, 2),
            (b'&', _) => (SyntaxKind::Amp, 1),
            (b'|', Some(b'|')) => (SyntaxKind::PipePipe, 2),
            // `|)` closes a tuple `(| … |)`; a bare `|` is the bitwise-OR glyph.
            (b'|', Some(b')')) => (SyntaxKind::PipeRParen, 2),
            (b'|', _) => (SyntaxKind::Pipe, 1),
            (b'<', Some(b'<')) => (SyntaxKind::LAngleAngle, 2),
            (b'<', Some(b'=')) => (SyntaxKind::LAngleEq, 2),
            (b'<', _) => (SyntaxKind::LAngle, 1),
            (b'>', Some(b'>')) => (SyntaxKind::RAngleAngle, 2),
            (b'>', Some(b'=')) => (SyntaxKind::RAngleEq, 2),
            (b'>', _) => (SyntaxKind::RAngle, 1),
            (b'-', Some(b'>')) => (SyntaxKind::Arrow, 2),
            (b'-', _) => (SyntaxKind::Minus, 1),
            (b'+', Some(b'+')) => (SyntaxKind::PlusPlus, 2),
            (b'+', _) => (SyntaxKind::Plus, 1),
            (b'*', _) => (SyntaxKind::Star, 1),
            // `/` is handled in `scan_slash_or_comment` to disambiguate
            // operator vs the three comment forms.
            (b'%', _) => (SyntaxKind::Percent, 1),
            (b'~', _) => (SyntaxKind::Tilde, 1),
            (b'^', _) => (SyntaxKind::Caret, 1),
            // `(|` opens a tuple `(| … |)` (maximal munch — never `(` then `|`).
            (b'(', Some(b'|')) => (SyntaxKind::LParenPipe, 2),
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
        // For non-ASCII inputs we report the first byte as a `\xNN`
        // escape so the message stays single-line and ASCII-safe.
        let message = describe_unknown(&self.src[start..self.pos]);
        self.push_lit_diag("E0001", message, start);
        SyntaxKind::Error
    }
}

#[derive(Debug, Clone, Copy)]
enum StringKind {
    DoubleQuoted,
    SingleQuoted,
}

#[derive(Debug, Clone, Copy)]
enum NumBase {
    Hex,
    Bin,
    Oct,
}

impl NumBase {
    const fn is_digit(self, b: u8) -> bool {
        match self {
            Self::Hex => b.is_ascii_hexdigit(),
            Self::Bin => matches!(b, b'0' | b'1'),
            Self::Oct => matches!(b, b'0'..=b'7'),
        }
    }

    const fn prefix_str(self) -> &'static str {
        match self {
            Self::Hex => "0x",
            Self::Bin => "0b",
            Self::Oct => "0o",
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Hex => "hex",
            Self::Bin => "binary",
            Self::Oct => "octal",
        }
    }
}

const fn is_ident_continue(b: u8) -> bool {
    matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')
}

/// Bytes that, if they immediately follow a numeric literal's digits,
/// signal one of the extended numeric forms not in v0 (hex `0x`, exponent
/// `1e10`, suffix `42u32`, underscore-separator `1_000`). Digits are not
/// in this set because the int/float scan consumes them first; the
/// trigger must be a letter or `_`.
const fn is_extended_numeric_start(b: u8) -> bool {
    matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'_')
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
mod tests;
