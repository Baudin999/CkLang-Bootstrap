#![forbid(unsafe_code)]

//! Predictive recursive-descent parser. Design rationale in
//! `docs/impl/03-parser.md`; per-slice mechanics in each module's
//! docstring (`stmt.rs`, `pattern.rs`, `match_expr.rs`, ...).
//!
//! Slice index (each per-module docstring carries the full mechanics):
//!
//! - **Slice 3** — `ModuleHeader` + `SourceFile` root + top-level loop.
//! - **Slice 5** — `RecordDecl` + minimal `TypeExpr` / `TypePath` /
//!   generic-list grammar.
//! - **Slice 6** — `DataDecl` (bare / positional / named-field variants).
//! - **Slice 7** — `FnDecl` signature + brace-balanced `Block`
//!   placeholder body (in `fn_decl.rs`).
//! - **Slice 8** — `TraitDecl` + `TraitMethod` (signature-only, in
//!   `trait_decl.rs`).
//! - **Slice 9** — `ImplDecl` (unified `<T>` form, in `impl_decl.rs`).
//! - **Slice 10** — Pratt expression core: `Literal`, `PathExpr`,
//!   `ParenExpr`, `CallExpr` / `ArgList`, `MemberExpr`, `UnaryExpr`,
//!   `BinaryExpr` (in `expr.rs`).
//! - **Slice 11** — wires the slice-10 core into `parse_block`; `Block`
//!   becomes a primary expression so nested blocks parse uniformly.
//!   Generalizes E0036 from "function body" to "block".
//! - **Slice 12** — `LetStmt` + `ExprStmt` fill the `Stmt*` slot in
//!   `Block`; `;` terminates every statement (in `stmt.rs`).
//! - **Slice 13** — pattern grammar (`LiteralPattern`, `IdentPattern`,
//!   `WildcardPattern`, `ListPattern`, `ConsPattern` +
//!   `PatternArgList` / `FieldPatternList` + `FieldPattern`,
//!   `RestPattern`, `TypeAssertPattern`) in `pattern.rs`. Subsumes the
//!   slice-12 `: TypeExpr` annotation slot via `TypeAssertPattern`.
//! - **Slice 14** — `MatchExpr` + `MatchArm` + `WhenGuard` in
//!   `match_expr.rs`; `match` wires in as a Pratt primary.
//! - **Slice 15** — `CatchStmt` / `DeferStmt` / `ReturnStmt` /
//!   `AssertStmt` in `stmt.rs`; dispatch lives in `parse_block_body`'s
//!   `try_parse_stmt_keyword` ahead of the speculative expression
//!   parse. All four reuse the slice-13 pattern and slice-10
//!   expression productions; only the four node kinds, five
//!   diagnostics (E0064..E0068), and dispatch branches are new.
//! - **Slice 16** — `ForStmt` in `stmt.rs`; reuses slice-13 patterns,
//!   slice-10 expression, slice-11 block. Adds three diagnostics
//!   (E0069..E0071) and one branch in `try_parse_stmt_keyword`. Closes
//!   the parser cascade locked 2026-05-21.
//!
//! Locked-but-unimplemented top-level keywords (`const`, `effect`,
//! `test`, `actor`) ship as placeholder parsers: they consume the
//! keyword, brace-balance to the next top-level synchronization token,
//! and emit E0012 so downstream stages skip the region without losing
//! parse coverage. The infrastructure (cursor, trivia skipping,
//! builder, sync-set) is generic over the production set, so later
//! slices replace placeholders without re-touching the cursor.
//!
//! Parser-level diagnostic codes:
//!
//! | Code  | Meaning                                                          |
//! |-------|------------------------------------------------------------------|
//! | E0009 | file must start with `mod <Name>` header                         |
//! | E0010 | expected identifier after `mod`                                  |
//! | E0012 | declaration form not yet parsed in this slice                    |
//! | E0013 | unexpected token at top level (expected a declaration keyword)   |
//! | E0014 | expected record name (identifier) after `record`                 |
//! | E0015 | expected `{` after record header                                 |
//! | E0016 | expected `}` to close record body                                |
//! | E0017 | expected field name (identifier) or `}`                          |
//! | E0018 | expected `:` after record field name                             |
//! | E0019 | expected type                                                    |
//! | E0020 | expected `>` to close generic list                               |
//! | E0021 | expected identifier in traits clause                             |
//! | E0022 | expected generic parameter name (identifier)                     |
//! | E0023 | expected data name (identifier) after `data`                     |
//! | E0024 | expected `{` after data header                                   |
//! | E0025 | expected `}` to close data body                                  |
//! | E0026 | expected variant name (identifier) or `}`                        |
//! | E0027 | expected `)` to close positional variant payload                 |
//! | E0028 | expected `}` to close named-field variant payload                |
//! | E0029 | expected function name (identifier) after `fn`                   |
//! | E0030 | expected `(` to open parameter list                              |
//! | E0031 | expected parameter name (identifier) or `)`                      |
//! | E0032 | expected `:` after parameter name                                |
//! | E0033 | expected `)` to close parameter list                             |
//! | E0034 | expected effect name (identifier) after `effect`                 |
//! | E0035 | expected `{` to open function body                               |
//! | E0036 | expected `}` to close block                                      |
//! | E0037 | expected trait name (identifier) after `trait`                   |
//! | E0038 | expected `{` after trait header                                  |
//! | E0039 | expected `}` to close trait body                                 |
//! | E0040 | expected `fn` to start a trait method, or `}`                    |
//! | E0041 | expected trait method name (identifier) after `fn`               |
//! | E0042 | expected trait name (identifier) after `impl`                    |
//! | E0043 | expected `<...>` type arguments after impl trait name            |
//! | E0044 | expected `{` after impl header                                   |
//! | E0045 | expected `}` to close impl body                                  |
//! | E0046 | expected `fn` to start an impl method, or `}`                    |
//! | E0047 | boolean-keyword operator requires parentheses (precedence undecided) |
//! | E0048 | expected expression                                              |
//! | E0049 | expected `)` to close parenthesized expression                   |
//! | E0050 | expected `)` to close argument list                              |
//! | E0051 | expected identifier after `.`                                    |
//! | E0052 | expected identifier after `::`                                   |
//! | E0053 | expected pattern after `let`                                     |
//! | E0054 | expected `=` in let binding                                      |
//! | E0055 | expected `;` to terminate statement                              |
//! | E0056 | expected pattern                                                 |
//! | E0057 | expected `]` to close list pattern                               |
//! | E0058 | expected `)` to close pattern argument list                      |
//! | E0059 | expected `}` to close field pattern list                         |
//! | E0060 | expected field name (identifier) or `..` in field pattern        |
//! | E0061 | expected `{` to open match body                                  |
//! | E0062 | expected `}` to close match body                                 |
//! | E0063 | expected `->` in match arm                                       |
//! | E0064 | expected `(` after `assert`                                      |
//! | E0065 | expected `)` to close assert                                     |
//! | E0066 | expected `(` after `catch`                                       |
//! | E0067 | expected `)` to close catch binder                               |
//! | E0068 | expected `{` to open catch body                                  |
//! | E0069 | expected pattern after `for`                                     |
//! | E0070 | expected `in` after for-loop pattern                             |
//! | E0071 | expected `{` to open for-loop body                               |
//!
//! Codes are stable contract; see `docs/impl/03-parser.md` for the
//! canonical table.

use ck_diag::Diagnostic;
use ck_lex::{LexOutput, SyntaxKind, Token};
use ck_span::{BytePos, FileId, Span};
use ck_syntax::{SyntaxBuilder, SyntaxNode};

/// Result of parsing a single file: the CST plus any diagnostics
/// produced. The lexer's diagnostics are forwarded verbatim so callers
/// see one combined stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseOutput {
    pub tree: SyntaxNode,
    pub diagnostics: Vec<Diagnostic>,
}

/// Parse a lexed file into a CST. Never fatally fails — every production
/// either succeeds, emits an `Error` node + diagnostic and recovers, or
/// closes early at EOF.
#[must_use]
pub fn parse(file: FileId, lex_out: LexOutput) -> ParseOutput {
    let mut parser = Parser::new(file, lex_out);
    parser.parse_source_file();
    parser.finish()
}

struct Parser {
    file: FileId,
    tokens: Vec<Token>,
    /// Index into `tokens`; advances monotonically.
    cursor: usize,
    builder: SyntaxBuilder,
    diagnostics: Vec<Diagnostic>,
}

impl Parser {
    fn new(file: FileId, lex_out: LexOutput) -> Self {
        Self {
            file,
            tokens: lex_out.tokens,
            cursor: 0,
            builder: SyntaxBuilder::new(file),
            diagnostics: lex_out.diagnostics,
        }
    }

    fn finish(self) -> ParseOutput {
        ParseOutput {
            tree: self.builder.finish_root(),
            diagnostics: self.diagnostics,
        }
    }

    // -- Cursor / lookahead -------------------------------------------------

    /// Kind of the current non-trivia token. Returns `Eof` if the cursor
    /// is past the end. Trivia is *not* skipped here — the parser sees
    /// the raw token under the cursor; trivia is folded into the active
    /// node by `bump`. This keeps the cursor in lockstep with the
    /// token vector while still letting the parser ask "what's next of
    /// interest?".
    fn current(&self) -> SyntaxKind {
        self.peek_non_trivia(0)
    }

    /// Look ahead `n` non-trivia tokens. `nth(0) == current()`. Slice 3
    /// only uses `current()`; later productions (`is not`, `::<` turbofish,
    /// `->` after `)`) need one-token lookahead, per the table in
    /// `docs/impl/03-parser.md#lookahead`.
    #[allow(dead_code)]
    // Reason: lookahead helper for productions in slice 4+. Keeping it
    // alongside `current()` means later productions don't have to
    // re-introduce the cursor concept.
    fn nth(&self, n: usize) -> SyntaxKind {
        self.peek_non_trivia(n)
    }

    fn peek_non_trivia(&self, mut n: usize) -> SyntaxKind {
        let mut idx = self.cursor;
        loop {
            let Some(tok) = self.tokens.get(idx) else {
                return SyntaxKind::Eof;
            };
            if is_trivia(tok.kind) {
                idx += 1;
                continue;
            }
            if n == 0 {
                return tok.kind;
            }
            n -= 1;
            idx += 1;
        }
    }

    fn at(&self, kind: SyntaxKind) -> bool {
        self.current() == kind
    }

    /// End-of-input check. True once the cursor sits on (or past) the
    /// trailing `Eof` token. Equivalent to `current() == Eof`.
    fn at_eof(&self) -> bool {
        self.at(SyntaxKind::Eof)
    }

    // -- Consume / advance --------------------------------------------------

    /// Consume any trivia tokens between the cursor and the next
    /// non-trivia token, pushing each into the active builder frame.
    fn eat_trivia(&mut self) {
        while let Some(tok) = self.tokens.get(self.cursor) {
            if !is_trivia(tok.kind) {
                break;
            }
            self.builder.token(*tok);
            self.cursor += 1;
        }
    }

    /// Eat any leading trivia, then consume the current token into the
    /// active builder frame. The caller asserts via `current()`/`at()`
    /// that the next non-trivia token is the one they intend to take.
    ///
    /// Calling `bump` at `Eof` is a no-op for the cursor but still
    /// consumes preceding trivia — useful when closing a node that
    /// trails into end-of-file trivia.
    fn bump(&mut self) {
        self.eat_trivia();
        if let Some(tok) = self.tokens.get(self.cursor).copied() {
            if tok.kind == SyntaxKind::Eof {
                return;
            }
            self.builder.token(tok);
            self.cursor += 1;
        }
    }

    /// If `current() == kind`, consume it and return true; otherwise
    /// emit a diagnostic-bearing zero-width Error node in its place and
    /// return false.
    fn expect(&mut self, kind: SyntaxKind, code: &'static str, message: &'static str) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            self.emit_error_at_cursor(code, message);
            false
        }
    }

    /// Push a zero-width Error node at the current cursor span and
    /// attach the diagnostic. Used when a required token is missing.
    fn emit_error_at_cursor(&mut self, code: &'static str, message: &'static str) {
        let span = self.cursor_span();
        self.builder.start_node(SyntaxKind::Error);
        self.builder.finish_node();
        self.diagnostics
            .push(Diagnostic::error(code, message, span));
    }

    fn cursor_span(&self) -> Span {
        // The cursor span is a zero-width point at the start of the next
        // non-trivia token (or Eof). This is the position a diagnostic
        // should point at when reporting "expected X here".
        let mut idx = self.cursor;
        while let Some(tok) = self.tokens.get(idx) {
            if !is_trivia(tok.kind) {
                let pos = tok.span.start;
                return Span::new(self.file, pos, pos);
            }
            idx += 1;
        }
        // No more tokens — point at EOF.
        let last = self.tokens.last().map_or(BytePos(0), |t| t.span.end);
        Span::new(self.file, last, last)
    }

    // -- Productions --------------------------------------------------------

    fn parse_source_file(&mut self) {
        self.builder.start_node(SyntaxKind::SourceFile);

        // Per docs/modules.md, `mod <Name>` is mandatory and is the
        // file's first non-trivia construct. Leading trivia (shebang-
        // like banners, doc comments, blank lines) is allowed and
        // attached as siblings before the header.
        self.eat_trivia();
        if self.at(SyntaxKind::Mod) {
            self.parse_module_header();
            self.parse_top_level_items();
        } else if !self.at_eof() {
            // The file has content but doesn't start with `mod`.
            // Emit one diagnostic at the offending token; consume the
            // rest of the file as an Error node so trivia and tokens
            // are preserved losslessly. We do not attempt to parse
            // top-level items in this branch: the missing header is a
            // structural error and downstream stages already skip the
            // Error region.
            self.parse_missing_mod_header_error();
        } else {
            // Empty file (only trivia + Eof). Still an E0009 — the doc
            // says every file must start with `mod`.
            self.emit_error_at_cursor("E0009", "file must start with `mod <Name>` header");
        }

        // Any trailing trivia between the last consumed token and EOF
        // is attached as siblings under SourceFile so the tree stays
        // byte-complete.
        self.eat_trivia();
        // Skip past the synthetic Eof token if present; it is not part
        // of the CST.
        if let Some(tok) = self.tokens.get(self.cursor)
            && tok.kind == SyntaxKind::Eof
        {
            self.cursor += 1;
        }

        // The SourceFile root frame is closed by `finish_root` in
        // `Parser::finish`, not here — `finish_node` would panic on the
        // outermost frame by design.
    }

    fn parse_module_header(&mut self) {
        self.builder.start_node(SyntaxKind::ModuleHeader);
        self.bump(); // consume `mod`
        self.expect(
            SyntaxKind::Ident,
            "E0010",
            "expected module name (identifier) after `mod`",
        );
        self.builder.finish_node();
    }

    fn parse_missing_mod_header_error(&mut self) {
        // Diagnostic points at the offending first non-trivia token.
        let span = self.cursor_span();
        self.diagnostics.push(Diagnostic::error(
            "E0009",
            "file must start with `mod <Name>` header",
            span,
        ));
        // Wrap the rest of the file in one Error node so the recovery
        // boundary is visible in the CST.
        self.builder.start_node(SyntaxKind::Error);
        while let Some(tok) = self.tokens.get(self.cursor).copied() {
            if tok.kind == SyntaxKind::Eof {
                break;
            }
            self.builder.token(tok);
            self.cursor += 1;
        }
        self.builder.finish_node();
    }

    // -- Top-level item loop -----------------------------------------------

    fn parse_top_level_items(&mut self) {
        loop {
            self.eat_trivia();
            if self.at_eof() {
                return;
            }
            match self.current() {
                SyntaxKind::Record => self.parse_record_decl(),
                SyntaxKind::Data => self.parse_data_decl(),
                SyntaxKind::Fn => self.parse_fn_decl(),
                SyntaxKind::Trait => self.parse_trait_decl(),
                SyntaxKind::Impl => self.parse_impl_decl(),
                // Locked-but-not-yet-implemented decl keywords. Each
                // recognizes its leading keyword and skips to the next
                // synchronization point via brace balance. The full
                // production replaces the placeholder in a later slice.
                SyntaxKind::Const
                | SyntaxKind::Effect
                | SyntaxKind::Test
                | SyntaxKind::Actor
                | SyntaxKind::Mod => self.parse_placeholder_decl(),
                _ => self.parse_top_level_unexpected(),
            }
        }
    }

    /// Recognize a not-yet-implemented top-level declaration keyword,
    /// emit E0012, and brace-balance to the next sync point so the
    /// CST is still byte-complete and the parser keeps making progress.
    fn parse_placeholder_decl(&mut self) {
        let span = self.cursor_span();
        self.diagnostics.push(Diagnostic::error(
            "E0012",
            "declaration form not yet parsed in this slice",
            span,
        ));
        self.builder.start_node(SyntaxKind::Error);
        self.bump(); // consume the leading keyword
        self.skip_to_top_level_sync();
        self.builder.finish_node();
    }

    /// Top-level token that isn't a known declaration keyword. Emit
    /// E0013 once and skip to the next sync point.
    fn parse_top_level_unexpected(&mut self) {
        let span = self.cursor_span();
        self.diagnostics.push(Diagnostic::error(
            "E0013",
            "unexpected token at top level (expected a declaration keyword)",
            span,
        ));
        self.builder.start_node(SyntaxKind::Error);
        self.bump();
        self.skip_to_top_level_sync();
        self.builder.finish_node();
    }

    /// Brace-balanced scan to the next top-level synchronization point.
    /// Stops when a top-level decl keyword is seen at brace depth 0,
    /// or at EOF. Used by every top-level recovery path.
    fn skip_to_top_level_sync(&mut self) {
        let mut depth: u32 = 0;
        while !self.at_eof() {
            let kind = self.current();
            if kind == SyntaxKind::LBrace {
                depth = depth.saturating_add(1);
                self.bump();
                continue;
            }
            if kind == SyntaxKind::RBrace {
                if depth == 0 {
                    // Unmatched close at top level — consume and keep
                    // scanning so we don't loop forever on stray `}`.
                    self.bump();
                    continue;
                }
                depth -= 1;
                self.bump();
                continue;
            }
            if depth == 0 && is_top_level_decl_start(kind) {
                return;
            }
            self.bump();
        }
    }

    // -- Record declaration ------------------------------------------------

    fn parse_record_decl(&mut self) {
        self.builder.start_node(SyntaxKind::RecordDecl);
        self.bump(); // consume `record`
        self.expect(
            SyntaxKind::Ident,
            "E0014",
            "expected record name (identifier) after `record`",
        );
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_params();
        }
        if self.at(SyntaxKind::Traits) {
            self.parse_traits_clause();
        }
        if self.at(SyntaxKind::LBrace) {
            self.parse_record_body();
        } else {
            self.emit_error_at_cursor("E0015", "expected `{` after record header");
        }
        self.builder.finish_node();
    }

    fn parse_record_body(&mut self) {
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at_eof() {
                self.emit_error_at_cursor("E0016", "expected `}` to close record body");
                return;
            }
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.at(SyntaxKind::Ident) {
                self.parse_record_field();
                continue;
            }
            // Not an identifier, not `}`, not EOF — emit one diagnostic
            // pointing at the offending token, consume it as an Error
            // node, and keep going so multi-error recovery works.
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0017",
                "expected field name (identifier) or `}`",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
    }

    fn parse_record_field(&mut self) {
        self.builder.start_node(SyntaxKind::RecordField);
        self.bump(); // consume the field-name Ident (validated by caller)
        self.expect(SyntaxKind::Colon, "E0018", "expected `:` after field name");
        self.parse_type_expr();
        // Optional trailing comma. We don't pre-eat trivia: `at` peeks
        // past trivia, and only the bump-on-match path absorbs it.
        // That way a field's span ends at its last significant token
        // (Comma if present, else end of TypeExpr) — symmetric for
        // commas-everywhere and trailing-comma-omitted styles.
        if self.at(SyntaxKind::Comma) {
            self.bump();
        }
        self.builder.finish_node();
    }

    fn parse_generic_params(&mut self) {
        // `<` Ident (`,` Ident)* `>` — slice 5 accepts ordinary binder
        // names with no constraints. Constraints (`where T: Bound`)
        // arrive with the resolver/type-checker slice.
        self.builder.start_node(SyntaxKind::GenericParams);
        self.bump(); // consume `<`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RAngle) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0020", "expected `>` to close generic list");
                break;
            }
            // Each binder is just an Ident in v0. A missing one emits
            // E0022 ("generic parameter name") rather than reusing the
            // E0019 "expected type" code: the slots play different
            // grammatical roles (binder vs. type reference) and the
            // distinct code keeps the per-code stable-message rule
            // from the diagnostic registry intact.
            if !self.expect(
                SyntaxKind::Ident,
                "E0022",
                "expected generic parameter name (identifier)",
            ) {
                // Skip the offending token to avoid an infinite loop
                // on stray punctuation inside the generic list.
                if !matches!(self.current(), SyntaxKind::Comma | SyntaxKind::RAngle) {
                    self.bump();
                }
            }
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::RAngle) {
                // Missing comma between params — emit E0020 (close
                // bracket expected) once and break, letting the outer
                // production recover.
                self.emit_error_at_cursor("E0020", "expected `>` to close generic list");
                break;
            }
        }
        self.builder.finish_node();
    }

    fn parse_traits_clause(&mut self) {
        self.builder.start_node(SyntaxKind::TraitsClause);
        self.bump(); // consume `traits`
        loop {
            if !self.expect(
                SyntaxKind::Ident,
                "E0021",
                "expected identifier in traits clause",
            ) {
                break;
            }
            // No eat_trivia here: same reasoning as parse_record_field.
            // Trivia trailing the last Ident belongs to the parent so
            // the clause's span ends at its last significant token.
            if self.at(SyntaxKind::Comma) {
                self.bump();
                continue;
            }
            break;
        }
        self.builder.finish_node();
    }

    // -- Data declaration --------------------------------------------------

    fn parse_data_decl(&mut self) {
        self.builder.start_node(SyntaxKind::DataDecl);
        self.bump(); // consume `data`
        self.expect(
            SyntaxKind::Ident,
            "E0023",
            "expected data name (identifier) after `data`",
        );
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_params();
        }
        // No `traits` clause on data declarations: docs/types.md treats
        // each variant as a first-class type, and the trait-participation
        // story lives on records (and later, traits/impls). If we want
        // `data ... traits Show` later, parse_traits_clause is already
        // reusable.
        if self.at(SyntaxKind::LBrace) {
            self.parse_data_body();
        } else {
            self.emit_error_at_cursor("E0024", "expected `{` after data header");
        }
        self.builder.finish_node();
    }

    fn parse_data_body(&mut self) {
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at_eof() {
                self.emit_error_at_cursor("E0025", "expected `}` to close data body");
                return;
            }
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.at(SyntaxKind::Ident) {
                self.parse_data_variant();
                continue;
            }
            // Mirror parse_record_body: emit E0026 once, wrap the
            // offending token in an Error node, keep scanning so
            // multi-error recovery works.
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0026",
                "expected variant name (identifier) or `}`",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
    }

    fn parse_data_variant(&mut self) {
        self.builder.start_node(SyntaxKind::DataVariant);
        self.bump(); // consume the variant-name Ident (validated by caller)
        // Payload shape is decided by the next non-trivia token. A bare
        // variant has none; `(` starts positional; `{` starts named.
        match self.current() {
            SyntaxKind::LParen => self.parse_variant_positional(),
            SyntaxKind::LBrace => self.parse_variant_named(),
            _ => {}
        }
        // Trailing comma between variants — same convention as record
        // fields (no eat_trivia first; trivia goes to the parent).
        if self.at(SyntaxKind::Comma) {
            self.bump();
        }
        self.builder.finish_node();
    }

    fn parse_variant_positional(&mut self) {
        self.builder.start_node(SyntaxKind::VariantPositional);
        self.bump(); // consume `(`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RParen) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor(
                    "E0027",
                    "expected `)` to close positional variant payload",
                );
                break;
            }
            self.parse_type_expr();
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::RParen) {
                self.emit_error_at_cursor(
                    "E0027",
                    "expected `)` to close positional variant payload",
                );
                break;
            }
        }
        self.builder.finish_node();
    }

    fn parse_variant_named(&mut self) {
        self.builder.start_node(SyntaxKind::VariantNamed);
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at_eof() {
                self.emit_error_at_cursor(
                    "E0028",
                    "expected `}` to close named-field variant payload",
                );
                break;
            }
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                break;
            }
            if self.at(SyntaxKind::Ident) {
                // Reuse the record-field production: a named-variant
                // field is structurally identical (`name: TypeExpr`)
                // and the AST projection wants both to walk the same.
                self.parse_record_field();
                continue;
            }
            // Stray token inside the named-variant body — same recovery
            // pattern as record bodies, reusing E0017 because the slot's
            // grammatical role (field name or close brace) is identical
            // to a record's. A distinct E-code would imply a distinct
            // expected set, and there isn't one.
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0017",
                "expected field name (identifier) or `}`",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
        self.builder.finish_node();
    }

    // -- Type expressions --------------------------------------------------

    fn parse_type_expr(&mut self) {
        self.eat_trivia();
        if !self.at(SyntaxKind::Ident) {
            self.emit_error_at_cursor("E0019", "expected type");
            return;
        }
        self.builder.start_node(SyntaxKind::TypeExpr);
        self.parse_type_path();
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_args();
        }
        self.builder.finish_node();
    }

    fn parse_type_path(&mut self) {
        // `Ident (:: Ident)*` per docs/syntax.md. The caller has
        // already verified the leading Ident.
        self.builder.start_node(SyntaxKind::TypePath);
        self.bump(); // consume leading Ident
        loop {
            if !self.at(SyntaxKind::Colon2) {
                break;
            }
            self.bump(); // consume `::`
            if !self.expect(SyntaxKind::Ident, "E0019", "expected type") {
                break;
            }
        }
        self.builder.finish_node();
    }

    fn parse_generic_args(&mut self) {
        self.builder.start_node(SyntaxKind::GenericArgs);
        self.bump(); // consume `<`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RAngle) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0020", "expected `>` to close generic list");
                break;
            }
            self.parse_type_expr();
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::RAngle) {
                self.emit_error_at_cursor("E0020", "expected `>` to close generic list");
                break;
            }
        }
        self.builder.finish_node();
    }
}

/// True iff `kind` can start a top-level declaration. The set is the
/// union of locked decl keywords; placeholder slices recognize the
/// same set so the synchronization rule is one table for the whole
/// parser.
const fn is_top_level_decl_start(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Mod
            | SyntaxKind::Record
            | SyntaxKind::Data
            | SyntaxKind::Fn
            | SyntaxKind::Const
            | SyntaxKind::Effect
            | SyntaxKind::Trait
            | SyntaxKind::Actor
            | SyntaxKind::Impl
            | SyntaxKind::Test
    )
}

const fn is_trivia(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace
            | SyntaxKind::Newline
            | SyntaxKind::LineComment
            | SyntaxKind::BlockComment
            | SyntaxKind::DocComment
    )
}

mod expr;
mod fn_decl;
mod impl_decl;
mod match_expr;
mod pattern;
mod stmt;
mod trait_decl;

#[cfg(test)]
mod tests;
