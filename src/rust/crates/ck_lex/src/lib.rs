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
        self.push_lit_diag("E0002", "unterminated block comment", start);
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
mod tests;
