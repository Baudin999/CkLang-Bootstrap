#![forbid(unsafe_code)]

//! Hand-rolled, single-pass lexer. Per `docs/impl/02-lexer.md`.
//!
//! Slice 1 emitted: whitespace, newlines, ASCII identifiers, decimal integer
//! literals, and the punctuation/operator tokens. Slice 2 adds: line, block,
//! and doc comments; the keyword table (boolean keywords, reserved keywords,
//! `true`/`false`); decimal floats; string and char literals with the
//! conservative escape table. Full XID identifiers, multi-line strings, and
//! extended numeric literals land in later slices.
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

/// Every distinguishable token *and* CST node kind in the language. One
/// enum, one kind per distinguishable thing — terminal tokens emitted by
/// the lexer (`Ident`, `Plus`, ...) and non-terminal node kinds emitted
/// by the parser (`SourceFile`, `ModuleHeader`, ...) share the same
/// namespace, mirroring rust-analyzer's `SyntaxKind`. The `SyntaxChild`
/// wrapper in `ck_syntax` disambiguates token vs node when traversing
/// the CST. Identifier text and literal values are not stored on tokens;
/// consumers re-slice the source via the token's `span`.
///
/// Variants that slice 1 does not yet emit are still listed: keeping them
/// in the enum from day 1 is cheaper than adding them later and lets the
/// parser reference them without a placeholder layer. Slice 2 added
/// keyword / literal / trivia recognition; slice 3 adds the first parser
/// node kinds.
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
    Traits,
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

    // -- Parser node kinds (never emitted by the lexer) --
    /// Root node of a parsed `.ck` (or `.ckh`) file. Always present even
    /// for an empty file: an empty `SourceFile` containing only trivia
    /// and Eof is the well-formed empty-program tree.
    SourceFile,
    /// `mod Name` header line — the first non-trivia construct in every
    /// CkLang file ([modules.md](../../../../docs/modules.md)).
    ModuleHeader,
    /// `record Name <Generics>? <Traits>? { Field* }` declaration
    /// ([records.md](../../../../docs/records.md)). Slice 5.
    RecordDecl,
    /// One `name: TypeExpr` slot inside a `RecordDecl` body. Defaults
    /// (`= expr`) are not parsed in slice 5 — they arrive with the
    /// expression parser.
    RecordField,
    /// Optional `< Ident (, Ident)* >` binder list immediately after a
    /// declaration's name (`record Pair<A, B>`, `fn split<T>`). The
    /// inner segments are bare `Ident` tokens; no constraints in slice 5.
    GenericParams,
    /// Optional `< TypeExpr (, TypeExpr)* >` argument list at a type
    /// reference (`List<T>`, `Map<String, Int>`).
    GenericArgs,
    /// `traits Ident (, Ident)*` clause on a record declaration
    /// ([records.md#trait-participation](../../../../docs/records.md)).
    TraitsClause,
    /// Any type reference position. Wraps a [`TypePath`] plus an
    /// optional [`GenericArgs`]. Wrapping every type in `TypeExpr`
    /// keeps the AST projection uniform across field/return/param
    /// positions.
    TypeExpr,
    /// `Ident (:: Ident)*` — the path-into-types operator from
    /// [syntax.md](../../../../docs/syntax.md#the-orthogonal-four-symbol-rule).
    /// Always present inside a `TypeExpr`, even for a single segment, so
    /// the AST has one accessor for the head identifier.
    TypePath,

    // -- Error / sentinel --
    /// The `Error` variant is *intentionally* shared between token-error
    /// (invalid byte sequence, malformed literal — emitted by the lexer)
    /// and node-error (parser recovery point covering one or more tokens
    /// that did not match any production). Context — `SyntaxChild::Token`
    /// vs `SyntaxChild::Node` — disambiguates.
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
            b'/' => self.scan_slash_or_comment(start),
            b'"' => self.scan_string_lit(start),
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
        let span = Span::new(
            self.file,
            BytePos(clamp_to_u32(start)),
            BytePos(clamp_to_u32(self.pos)),
        );
        self.diagnostics.push(Diagnostic::error(
            "E0002",
            "unterminated block comment",
            span,
        ));
        SyntaxKind::Error
    }

    /// Numeric literal: decimal int / float, hex (`0x`), binary (`0b`), or
    /// octal (`0o`). Lowercase prefix only — `0X1F` falls through to the
    /// decimal path and triggers E0008 ("unsupported form").
    ///
    /// Underscore separators are allowed only between two digits of the
    /// same base (`1_000`, `0xCAFE_BABE`, `3.141_592`). Leading, trailing,
    /// or consecutive underscores produce E0011.
    ///
    /// A trailing `.` (`42.`) is `IntLit` `Dot` — the float branch requires
    /// a digit on both sides of the dot. Exponents (`1e10`) and type
    /// suffixes (`42u32`) are not v0 and produce E0008.
    fn scan_number_lit(&mut self, start: usize) -> SyntaxKind {
        // Lowercase base prefix dispatch. `0` followed by `x`/`b`/`o`
        // selects the based-int scanner; everything else (including
        // uppercase `0X`/`0B`/`0O`) falls through to the decimal path so
        // a single E0008 catches all "unsupported numeric form" cases.
        if self.src[self.pos] == b'0' && self.pos + 1 < self.src.len() {
            let base = match self.src[self.pos + 1] {
                b'x' => Some(NumBase::Hex),
                b'b' => Some(NumBase::Bin),
                b'o' => Some(NumBase::Oct),
                _ => None,
            };
            if let Some(base) = base {
                return self.scan_based_int(start, base);
            }
        }
        self.scan_decimal_number(start)
    }

    /// Scan a `0x` / `0b` / `0o` integer body. Called with `self.pos`
    /// pointing at the leading `0`; consumes the prefix internally.
    fn scan_based_int(&mut self, start: usize, base: NumBase) -> SyntaxKind {
        self.pos += 2; // consume `0x` / `0b` / `0o`

        let mut digit_count: usize = 0;
        let mut malformed: Option<&'static str> = None;

        loop {
            if self.pos >= self.src.len() {
                break;
            }
            let b = self.src[self.pos];
            if base.is_digit(b) {
                self.pos += 1;
                digit_count += 1;
                continue;
            }
            if b == b'_' {
                if digit_count > 0
                    && self.pos + 1 < self.src.len()
                    && base.is_digit(self.src[self.pos + 1])
                {
                    self.pos += 2;
                    digit_count += 1;
                    continue;
                }
                malformed = Some(if digit_count == 0 {
                    "underscore separator must be preceded by a digit"
                } else if self.pos + 1 < self.src.len() && self.src[self.pos + 1] == b'_' {
                    "consecutive underscores are not allowed"
                } else {
                    "cannot end with an underscore separator"
                });
                break;
            }
            if is_ident_continue(b) {
                // Non-base digit (e.g. `G` in hex) or trailing suffix.
                malformed = Some("invalid digit");
                break;
            }
            break;
        }

        if let Some(reason) = malformed {
            self.sweep_to_literal_end();
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            self.diagnostics.push(Diagnostic::error(
                "E0011",
                format!("malformed {} literal: {reason}", base.name()),
                span,
            ));
            return SyntaxKind::Error;
        }

        if digit_count == 0 {
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            self.diagnostics.push(Diagnostic::error(
                "E0011",
                format!(
                    "{} literal `{}` requires at least one digit after the prefix",
                    base.name(),
                    base.prefix_str(),
                ),
                span,
            ));
            return SyntaxKind::Error;
        }

        SyntaxKind::IntLit
    }

    fn scan_decimal_number(&mut self, start: usize) -> SyntaxKind {
        if let Err(reason) = self.consume_dec_digit_run() {
            self.sweep_to_literal_end();
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            self.diagnostics.push(Diagnostic::error(
                "E0011",
                format!("malformed numeric literal: {reason}"),
                span,
            ));
            return SyntaxKind::Error;
        }

        // Float branch requires a digit on BOTH sides of the dot:
        // `42.` → `IntLit Dot`, `3.14` → `FloatLit`, `0..10` → range. A `_`
        // immediately after the dot does not start a float either, so
        // `3._x` is `IntLit Dot Ident`.
        let mut is_float = false;
        if self.pos + 1 < self.src.len()
            && self.src[self.pos] == b'.'
            && self.src[self.pos + 1].is_ascii_digit()
        {
            is_float = true;
            self.pos += 1; // consume `.`
            if let Err(reason) = self.consume_dec_digit_run() {
                self.sweep_to_literal_end();
                let span = Span::new(
                    self.file,
                    BytePos(clamp_to_u32(start)),
                    BytePos(clamp_to_u32(self.pos)),
                );
                self.diagnostics.push(Diagnostic::error(
                    "E0011",
                    format!("malformed numeric literal: {reason}"),
                    span,
                ));
                return SyntaxKind::Error;
            }
        }

        // Catch extended-literal forms (suffix `42u32`, exponent `1e10`,
        // uppercase base prefix `0X1F`) eagerly so the user sees a lexer
        // diagnostic instead of a cryptic downstream parse error. Trigger
        // is a letter or `_` immediately after the digit run; the whole
        // ident-continue tail folds into the bad-literal span.
        if self.pos < self.src.len() && is_extended_numeric_start(self.src[self.pos]) {
            self.sweep_to_literal_end();
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            self.diagnostics.push(Diagnostic::error(
                "E0008",
                "extended numeric literal not yet supported (type suffixes like `42u32`, exponent notation like `1e10`, and uppercase base prefixes like `0X1F` are not in v0)",
                span,
            ));
            return SyntaxKind::Error;
        }

        if is_float {
            SyntaxKind::FloatLit
        } else {
            SyntaxKind::IntLit
        }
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
                self.push_unterminated("E0003", "unterminated string literal", start);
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
                    self.push_unterminated("E0003", "unterminated string literal", start);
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

    /// `'x'` char. Escape table mirrors strings, plus `\'`. Empty `''` is
    /// E0006; more than one character between the quotes (e.g. `'ab'`) is
    /// E0007; unterminated is E0005.
    fn scan_char_lit(&mut self, start: usize) -> SyntaxKind {
        self.pos += 1; // consume opening `'`
        if self.pos >= self.src.len() {
            self.push_unterminated("E0005", "unterminated character literal", start);
            return SyntaxKind::Error;
        }
        if self.src[self.pos] == b'\'' {
            self.pos += 1;
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            self.diagnostics
                .push(Diagnostic::error("E0006", "empty character literal", span));
            return SyntaxKind::Error;
        }

        let mut had_error = false;
        // Consume one logical character (a raw byte run for a UTF-8
        // codepoint, or one escape sequence).
        match self.src[self.pos] {
            b'\n' | b'\r' => {
                self.push_unterminated("E0005", "unterminated character literal", start);
                return SyntaxKind::Error;
            }
            b'\\' => {
                if !self.consume_string_escape(StringKind::SingleQuoted) {
                    had_error = true;
                }
            }
            lead => {
                let width = utf8_codepoint_width(lead)
                    .min(self.src.len() - self.pos)
                    .max(1);
                self.pos += width;
            }
        }

        // After one logical char, we must see the closing quote.
        if self.pos >= self.src.len() {
            self.push_unterminated("E0005", "unterminated character literal", start);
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
        // a multi-character literal. Consume until the closing quote (or
        // newline/EOF) so recovery is clean.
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
        if self.pos < self.src.len() && self.src[self.pos] == b'\'' {
            self.pos += 1;
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            self.diagnostics.push(Diagnostic::error(
                "E0007",
                "character literal must contain exactly one character",
                span,
            ));
            return SyntaxKind::Error;
        }
        self.push_unterminated("E0005", "unterminated character literal", start);
        SyntaxKind::Error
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

    fn push_unterminated(&mut self, code: &'static str, message: &'static str, start: usize) {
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
            // `/` is handled in `scan_slash_or_comment` to disambiguate
            // operator vs the three comment forms.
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

/// Map an identifier's raw bytes to a keyword kind, if any. Booleans, the
/// reserved word table from `docs/impl/02-lexer.md`, and `true`/`false`
/// all live here. `is not` is not a single keyword: the lexer emits
/// `Is` and `Not` as separate tokens and the parser combines them with
/// one-token lookahead (per `docs/impl/03-parser.md`).
fn keyword_lookup(bytes: &[u8]) -> Option<SyntaxKind> {
    let kw = match bytes {
        // Boolean keywords
        b"and" => SyntaxKind::And,
        b"or" => SyntaxKind::Or,
        b"not" => SyntaxKind::Not,
        b"is" => SyntaxKind::Is,
        // Boolean literals (live in the keyword table for grep-uniformity
        // even though their `SyntaxKind`s are named `*Kw`).
        b"true" => SyntaxKind::TrueKw,
        b"false" => SyntaxKind::FalseKw,
        // Reserved keywords
        b"actor" => SyntaxKind::Actor,
        b"assert" => SyntaxKind::Assert,
        b"catch" => SyntaxKind::Catch,
        b"const" => SyntaxKind::Const,
        b"data" => SyntaxKind::Data,
        b"defer" => SyntaxKind::Defer,
        b"effect" => SyntaxKind::Effect,
        b"fn" => SyntaxKind::Fn,
        b"impl" => SyntaxKind::Impl,
        b"match" => SyntaxKind::Match,
        b"mod" => SyntaxKind::Mod,
        b"provides" => SyntaxKind::Provides,
        b"record" => SyntaxKind::Record,
        b"return" => SyntaxKind::Return,
        b"spawn" => SyntaxKind::Spawn,
        b"state" => SyntaxKind::State,
        b"test" => SyntaxKind::Test,
        b"trait" => SyntaxKind::Trait,
        // Plural `traits` is distinct from singular `trait`: it introduces a
        // record's trait-participation clause (`record P traits Show, ...`)
        // per docs/records.md. Singular `trait` declares the trait itself.
        b"traits" => SyntaxKind::Traits,
        b"uses" => SyntaxKind::Uses,
        b"where" => SyntaxKind::Where,
        b"when" => SyntaxKind::When,
        b"with" => SyntaxKind::With,
        _ => return None,
    };
    Some(kw)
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

    // -- Slice 2 --

    fn diags(src: &str) -> Vec<&'static str> {
        lex(FileId(0), src)
            .diagnostics
            .iter()
            .map(|d| d.code)
            .collect()
    }

    #[test]
    fn line_comment_runs_to_eol() {
        assert_eq!(
            kinds("// hi\nx"),
            vec![
                SyntaxKind::LineComment,
                SyntaxKind::Newline,
                SyntaxKind::Ident,
                SyntaxKind::Eof,
            ]
        );
    }

    #[test]
    fn doc_comment_is_distinct_from_line_comment() {
        assert_eq!(
            kinds("/// doc\n"),
            vec![SyntaxKind::DocComment, SyntaxKind::Newline, SyntaxKind::Eof]
        );
    }

    #[test]
    fn quad_slash_is_line_comment_not_doc() {
        assert_eq!(
            kinds("//// banner\n"),
            vec![
                SyntaxKind::LineComment,
                SyntaxKind::Newline,
                SyntaxKind::Eof
            ]
        );
    }

    #[test]
    fn lone_slash_is_operator() {
        assert_eq!(
            kinds("a / b"),
            vec![
                SyntaxKind::Ident,
                SyntaxKind::Whitespace,
                SyntaxKind::Slash,
                SyntaxKind::Whitespace,
                SyntaxKind::Ident,
                SyntaxKind::Eof,
            ]
        );
    }

    #[test]
    fn block_comment_single_line() {
        assert_eq!(
            kinds("/* hi */ x"),
            vec![
                SyntaxKind::BlockComment,
                SyntaxKind::Whitespace,
                SyntaxKind::Ident,
                SyntaxKind::Eof,
            ]
        );
    }

    #[test]
    fn block_comment_multi_line() {
        let src = "/* a\nb\nc */";
        assert_eq!(kinds(src), vec![SyntaxKind::BlockComment, SyntaxKind::Eof]);
    }

    #[test]
    fn unterminated_block_comment_diagnoses_e0002() {
        let src = "/* never closed";
        let out = lex(FileId(0), src);
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0002");
    }

    #[test]
    fn keyword_table_basics() {
        assert_eq!(kinds("fn"), vec![SyntaxKind::Fn, SyntaxKind::Eof]);
        assert_eq!(kinds("actor"), vec![SyntaxKind::Actor, SyntaxKind::Eof]);
        assert_eq!(kinds("true"), vec![SyntaxKind::TrueKw, SyntaxKind::Eof]);
        assert_eq!(kinds("false"), vec![SyntaxKind::FalseKw, SyntaxKind::Eof]);
        assert_eq!(
            kinds("is"),
            vec![SyntaxKind::Is, SyntaxKind::Eof],
            "is is a single keyword; `is not` is parser-side"
        );
        assert_eq!(
            kinds("is not"),
            vec![
                SyntaxKind::Is,
                SyntaxKind::Whitespace,
                SyntaxKind::Not,
                SyntaxKind::Eof,
            ],
            "`is not` is two tokens at the lex level"
        );
    }

    #[test]
    fn keyword_prefix_is_still_ident() {
        // `fnord` starts with `fn` but is one Ident, not Fn + ord.
        assert_eq!(kinds("fnord"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
        assert_eq!(kinds("truely"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
    }

    #[test]
    fn underscore_prefixed_keyword_is_ident() {
        assert_eq!(kinds("_fn"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
    }

    #[test]
    fn float_literal() {
        assert_eq!(kinds("3.14"), vec![SyntaxKind::FloatLit, SyntaxKind::Eof]);
        assert_eq!(kinds("0.0"), vec![SyntaxKind::FloatLit, SyntaxKind::Eof]);
    }

    #[test]
    fn trailing_dot_is_int_then_dot() {
        assert_eq!(
            kinds("42."),
            vec![SyntaxKind::IntLit, SyntaxKind::Dot, SyntaxKind::Eof]
        );
    }

    #[test]
    fn dotdot_after_int_is_range() {
        // `0..10` is the half-open range from the syntax docs.
        assert_eq!(
            kinds("0..10"),
            vec![
                SyntaxKind::IntLit,
                SyntaxKind::DotDot,
                SyntaxKind::IntLit,
                SyntaxKind::Eof,
            ]
        );
    }

    // -- Slice 4: number literal extensions (hex/bin/oct + underscores) --

    #[test]
    fn hex_literal_basics() {
        assert_eq!(kinds("0x1F"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
        assert_eq!(kinds("0xff"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
        assert_eq!(kinds("0xFF"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
        assert_eq!(kinds("0xCAFE"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
        assert_eq!(kinds("0x0"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    }

    #[test]
    fn binary_literal_basics() {
        assert_eq!(kinds("0b0"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
        assert_eq!(kinds("0b1010"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
        assert_eq!(
            kinds("0b11111111"),
            vec![SyntaxKind::IntLit, SyntaxKind::Eof]
        );
    }

    #[test]
    fn octal_literal_basics() {
        assert_eq!(kinds("0o0"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
        assert_eq!(kinds("0o755"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
        assert_eq!(kinds("0o17"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    }

    #[test]
    fn decimal_underscore_separators() {
        assert_eq!(kinds("1_000"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
        assert_eq!(
            kinds("1_000_000"),
            vec![SyntaxKind::IntLit, SyntaxKind::Eof]
        );
        // float fractional part may also carry separators
        assert_eq!(
            kinds("3.141_592"),
            vec![SyntaxKind::FloatLit, SyntaxKind::Eof]
        );
        assert_eq!(
            kinds("12_345.678_901"),
            vec![SyntaxKind::FloatLit, SyntaxKind::Eof]
        );
    }

    #[test]
    fn hex_underscore_separators() {
        assert_eq!(
            kinds("0xCAFE_BABE"),
            vec![SyntaxKind::IntLit, SyntaxKind::Eof]
        );
        assert_eq!(
            kinds("0b1111_0000"),
            vec![SyntaxKind::IntLit, SyntaxKind::Eof]
        );
        assert_eq!(kinds("0o17_55"), vec![SyntaxKind::IntLit, SyntaxKind::Eof]);
    }

    #[test]
    fn empty_hex_body_diagnoses_e0011() {
        let out = lex(FileId(0), "0x");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.tokens[0].span.start, BytePos(0));
        assert_eq!(out.tokens[0].span.end, BytePos(2));
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0011");
    }

    #[test]
    fn invalid_hex_digit_diagnoses_e0011() {
        // `G` is not a hex digit but is ident-continue; the whole bad run
        // folds into one Error token.
        let out = lex(FileId(0), "0xFG");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.tokens[0].span.end, BytePos(4));
        assert_eq!(out.diagnostics[0].code, "E0011");
    }

    #[test]
    fn underscore_immediately_after_prefix_is_e0011() {
        let out = lex(FileId(0), "0x_FF");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics[0].code, "E0011");
    }

    #[test]
    fn double_underscore_in_int_is_e0011() {
        let out = lex(FileId(0), "1__0");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.tokens[0].span.end, BytePos(4));
        assert_eq!(out.diagnostics[0].code, "E0011");
    }

    #[test]
    fn trailing_underscore_in_int_is_e0011() {
        let out = lex(FileId(0), "1_");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics[0].code, "E0011");
    }

    #[test]
    fn trailing_underscore_in_float_fraction_is_e0011() {
        let out = lex(FileId(0), "1.5_");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics[0].code, "E0011");
    }

    #[test]
    fn type_suffix_is_extended_numeric_error() {
        assert_eq!(diags("42u32"), vec!["E0008"]);
    }

    #[test]
    fn exponent_form_is_extended_numeric_error() {
        assert_eq!(diags("1e10"), vec!["E0008"]);
    }

    #[test]
    fn uppercase_prefix_is_extended_numeric_error() {
        // `0X1F` is not recognized as a hex prefix; the `0` is an `IntLit`
        // and the trailing `X1F` triggers the suffix path → E0008.
        assert_eq!(diags("0X1F"), vec!["E0008"]);
        assert_eq!(diags("0B10"), vec!["E0008"]);
    }

    #[test]
    fn leading_underscore_before_digit_is_ident_not_numeric() {
        // `_1` enters the underscore-or-ident scanner; it is one Ident.
        assert_eq!(kinds("_1"), vec![SyntaxKind::Ident, SyntaxKind::Eof]);
    }

    #[test]
    fn dot_in_hex_does_not_form_a_float() {
        // `0xFF.5` lexes as IntLit Dot IntLit — there is no hex-float
        // in v0; the `.` is just a Dot punctuator.
        assert_eq!(
            kinds("0xFF.5"),
            vec![
                SyntaxKind::IntLit,
                SyntaxKind::Dot,
                SyntaxKind::IntLit,
                SyntaxKind::Eof,
            ]
        );
    }

    #[test]
    fn hex_then_dotdot_then_hex() {
        // `0xFF..0xAA` is the half-open range with hex bounds.
        assert_eq!(
            kinds("0xFF..0xAA"),
            vec![
                SyntaxKind::IntLit,
                SyntaxKind::DotDot,
                SyntaxKind::IntLit,
                SyntaxKind::Eof,
            ]
        );
    }

    // -- Slice 4: explicit literal-contract tests --
    // `EmptyString` vs `String` is a type-level split (types.md). The lexer
    // emits one `StringLit` either way; these tests pin that contract.

    #[test]
    fn empty_string_lexes_as_string_lit() {
        let out = lex(FileId(0), "\"\"");
        assert_eq!(
            out.tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
            vec![SyntaxKind::StringLit, SyntaxKind::Eof],
        );
        assert_eq!(out.tokens[0].span.start, BytePos(0));
        assert_eq!(out.tokens[0].span.end, BytePos(2));
        assert!(out.diagnostics.is_empty());
    }

    #[test]
    fn non_empty_string_lexes_as_string_lit() {
        let out = lex(FileId(0), r#""hello""#);
        assert_eq!(out.tokens[0].kind, SyntaxKind::StringLit);
        assert!(out.diagnostics.is_empty());
    }

    #[test]
    fn each_conservative_string_escape_individually() {
        for src in [
            r#""a\\b""#,
            r#""a\nb""#,
            r#""a\tb""#,
            r#""a\rb""#,
            r#""a\0b""#,
            r#""a\"b""#,
        ] {
            let out = lex(FileId(0), src);
            assert_eq!(
                out.tokens[0].kind,
                SyntaxKind::StringLit,
                "expected StringLit for {src}"
            );
            assert!(out.diagnostics.is_empty(), "unexpected diags for {src}");
        }
    }

    #[test]
    fn boolean_literals_have_dedicated_kinds() {
        // Booleans are NOT `Ident` — the lexer emits `TrueKw` / `FalseKw`.
        // The parser/type-checker treat these as boolean-literal expressions.
        assert_eq!(kinds("true"), vec![SyntaxKind::TrueKw, SyntaxKind::Eof]);
        assert_eq!(kinds("false"), vec![SyntaxKind::FalseKw, SyntaxKind::Eof]);
    }

    #[test]
    fn boolean_prefixes_are_idents() {
        // `truely`, `truthy`, `falseness` all start with `true`/`false` but
        // are single identifiers, not Keyword + Ident.
        for src in ["truely", "truthy", "falseness", "falsework"] {
            assert_eq!(
                kinds(src),
                vec![SyntaxKind::Ident, SyntaxKind::Eof],
                "expected one Ident token for {src}"
            );
        }
    }

    #[test]
    fn char_literal_with_multibyte_utf8_scalar() {
        // The lexer treats one UTF-8 codepoint as one character. `'é'`
        // (two bytes) is a single CharLit; the parser/type-checker can
        // later validate it's a valid Unicode scalar.
        let out = lex(FileId(0), "'é'");
        assert_eq!(out.tokens[0].kind, SyntaxKind::CharLit);
        assert_eq!(out.tokens[0].span.start, BytePos(0));
        // 1 byte for `'` + 2 bytes for `é` + 1 byte for `'` = 4 bytes
        assert_eq!(out.tokens[0].span.end, BytePos(4));
        assert!(out.diagnostics.is_empty());
    }

    #[test]
    fn string_literal_basic() {
        assert_eq!(
            kinds("\"hello\""),
            vec![SyntaxKind::StringLit, SyntaxKind::Eof]
        );
        assert_eq!(kinds("\"\""), vec![SyntaxKind::StringLit, SyntaxKind::Eof]);
    }

    #[test]
    fn string_escapes_recognised() {
        assert_eq!(
            kinds(r#""a\nb\t\\\0\r\"""#),
            vec![SyntaxKind::StringLit, SyntaxKind::Eof]
        );
    }

    #[test]
    fn string_unrecognized_escape_is_error() {
        let out = lex(FileId(0), r#""a\q""#);
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0004");
    }

    #[test]
    fn unterminated_string_at_eof() {
        let out = lex(FileId(0), "\"oops");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics[0].code, "E0003");
    }

    #[test]
    fn unterminated_string_at_newline() {
        let out = lex(FileId(0), "\"oops\nrest");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics[0].code, "E0003");
        // recovery: newline and the next ident still tokenize
        let kinds: Vec<_> = out.tokens.iter().map(|t| t.kind).collect();
        assert!(kinds.contains(&SyntaxKind::Newline));
        assert!(kinds.contains(&SyntaxKind::Ident));
    }

    #[test]
    fn char_literal_basic() {
        assert_eq!(kinds("'x'"), vec![SyntaxKind::CharLit, SyntaxKind::Eof]);
        assert_eq!(kinds(r"'\n'"), vec![SyntaxKind::CharLit, SyntaxKind::Eof]);
        assert_eq!(kinds(r"'\''"), vec![SyntaxKind::CharLit, SyntaxKind::Eof]);
    }

    #[test]
    fn empty_char_literal_diagnoses_e0006() {
        let out = lex(FileId(0), "''");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics[0].code, "E0006");
    }

    #[test]
    fn multi_char_literal_diagnoses_e0007() {
        let out = lex(FileId(0), "'ab'");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics[0].code, "E0007");
    }

    #[test]
    fn unterminated_char_literal_at_eof() {
        let out = lex(FileId(0), "'x");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics[0].code, "E0005");
    }

    #[test]
    fn char_unrecognized_escape_is_error() {
        let out = lex(FileId(0), r"'\q'");
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics[0].code, "E0004");
    }

    #[test]
    fn char_double_quote_escape_is_unrecognized() {
        // `\"` is a string escape only; inside `'...'` it's an unrecognized
        // escape, mirroring how `\'` is unrecognized inside `"..."`.
        let out = lex(FileId(0), r#"'\"'"#);
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics[0].code, "E0004");
    }

    #[test]
    fn string_single_quote_escape_is_unrecognized() {
        let out = lex(FileId(0), r#""\'""#);
        assert_eq!(out.tokens[0].kind, SyntaxKind::Error);
        assert_eq!(out.diagnostics[0].code, "E0004");
    }

    #[test]
    fn spans_after_slice2() {
        // Smoke-test that the new scanners produce contiguous spans.
        let src = "fn x = 3.14";
        assert_eq!(
            spans(src),
            vec![
                (0, 2),  // Fn
                (2, 3),  // ws
                (3, 4),  // x
                (4, 5),  // ws
                (5, 6),  // =
                (6, 7),  // ws
                (7, 11), // FloatLit
                (11, 11),
            ]
        );
    }
}
