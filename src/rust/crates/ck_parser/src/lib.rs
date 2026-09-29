#![forbid(unsafe_code)]

//! Predictive recursive-descent parser. Design rationale in
//! `docs/impl/03-parser.md`; per-slice mechanics in each module's
//! docstring (`stmt.rs`, `pattern.rs`, `match_expr.rs`, ...).
//!
//! Slice index, per-module ownership, and cascade order live in
//! `docs/impl/slices.md` (canonical) and each module's own docstring —
//! one canonical place per fact, not duplicated here.
//!
//! Every top-level declaration keyword has a real production (`record` /
//! `data` / `fn` / `trait` / `impl` / `const` / `effect` / `test` / `actor` /
//! `operator`), each in its own `*_decl.rs`; the `provides Effect` clause hangs
//! off the module header. The cursor / trivia / sync-set infrastructure is
//! generic over the production set. Per-slice ownership lives in
//! `docs/impl/slices.md`.
//!
//! Parser-level diagnostic codes are a stable contract; the canonical table
//! (code, message, emit site) lives in `docs/impl/03-parser.md#diagnostic-codes`
//! — one canonical place per fact, not duplicated here.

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

pub use config_block::parse_config;
pub use expr::LIST_LIT_MAX_ITEMS;
pub use operator_table::{Desugar, OperatorTable, standard_operator_table};

/// Parse a lexed file into a CST with the default operator table (settled from
/// the bundled `Operators.ck`). Never fatally fails — every production
/// succeeds, recovers via an `Error` node + diagnostic, or closes at EOF.
#[must_use]
pub fn parse(file: FileId, lex_out: LexOutput) -> ParseOutput {
    parse_with_operators(file, lex_out, standard_operator_table())
}

/// Parse driven by an explicit `operators` table — the content-driven entry
/// point (symbol set/fixity/precedence from `operators`, not Rust; operators
/// B1). Settles the standard table and backs the delete-a-declaration gate.
#[must_use]
pub fn parse_with_operators(
    file: FileId,
    lex_out: LexOutput,
    operators: &OperatorTable,
) -> ParseOutput {
    let mut parser = Parser::new(file, lex_out, operators.clone());
    parser.parse_source_file();
    parser.finish()
}

struct Parser {
    file: FileId,
    tokens: Vec<Token>,
    /// The content-driven operator set (from `Operators.ck`, never Rust;
    /// operators B1) — fed to the Pratt engine in `expr.rs`.
    operators: OperatorTable,
    /// Index into `tokens`; advances monotonically.
    cursor: usize,
    builder: SyntaxBuilder,
    diagnostics: Vec<Diagnostic>,
    /// Restriction flag: when set, a `{` in the postfix slot does **not**
    /// open a record literal — it is the body brace of the surrounding
    /// `if` / `while` / `for` / `match` construct. Set only while parsing a
    /// control-flow *head* expression (the condition / iterable / scrutinee);
    /// cleared again the moment parsing descends into a delimited group
    /// (`( … )`, `[ … ]`, an argument list, or a `{ … }` block body), where
    /// the brace ambiguity no longer exists. This is the standard "no struct
    /// literal" restriction (cf. Rust's `NO_STRUCT_LITERAL`) and is what lets
    /// an *empty* record literal — `Oops { }` — be recognized in argument
    /// position while `for x in xs { }` still reads `{ }` as the loop body.
    no_record_literal: bool,
}

impl Parser {
    fn new(file: FileId, lex_out: LexOutput, operators: OperatorTable) -> Self {
        Self {
            file,
            tokens: lex_out.tokens,
            operators,
            cursor: 0,
            builder: SyntaxBuilder::new(file),
            diagnostics: lex_out.diagnostics,
            no_record_literal: false,
        }
    }

    /// Run `f` with record-literal postfixes **suppressed** — `{` is treated
    /// as a body brace, not a record literal. Used for control-flow head
    /// expressions. Saves and restores the prior restriction so nesting
    /// composes (e.g. a `match` whose scrutinee contains another `if`).
    fn with_no_record_literal(&mut self, f: impl FnOnce(&mut Self)) {
        let saved = self.no_record_literal;
        self.no_record_literal = true;
        f(self);
        self.no_record_literal = saved;
    }

    /// Run `f` with record-literal postfixes **allowed** — clears the
    /// restriction for the duration. Used when parsing descends into a
    /// delimited group (`( … )`, `[ … ]`, an argument list, a block body),
    /// where a `{` after a path can only be a record literal.
    fn with_record_literal(&mut self, f: impl FnOnce(&mut Self)) {
        let saved = self.no_record_literal;
        self.no_record_literal = false;
        f(self);
        self.no_record_literal = saved;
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

    /// Kind of the most recently *consumed* non-trivia token, or `Eof` before
    /// the first one. [`Self::current`] looking backwards: it answers "what
    /// did the production just finish on?".
    ///
    /// One caller — the block loop's brace-terminated statement test
    /// (`fn_decl.rs`). Which token a production ENDED on is the only honest
    /// way to tell `if c { … }` (a `BlockExprStmt`, terminated by its `}`)
    /// from `if c { 1 } else { 2 } + n` (an ordinary `Expr` that merely
    /// *starts* with `if` and needs its `;`). The head token cannot
    /// distinguish them.
    fn prev_non_trivia(&self) -> SyntaxKind {
        self.tokens[..self.cursor]
            .iter()
            .rev()
            .find(|tok| !is_trivia(tok.kind))
            .map_or(SyntaxKind::Eof, |tok| tok.kind)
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
    ///
    /// The message is `impl Into<String>` rather than `&'static str` so a
    /// diagnostic that must name a DECLARED limit can render it from the
    /// constant that enforces it (E0148 and the list-literal cap), instead of
    /// spelling the number a second time in prose where it can drift.
    fn emit_error_at_cursor(&mut self, code: &'static str, message: impl Into<String>) {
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
        // Optional `provides Effect` clause (slice 28). A provider module
        // names the effect it implements in its header; the file's top-level
        // `fn`s are the operation implementations. There is no nested
        // `mod X provides Effect { ... }` block — `docs/modules.md` forbids
        // `mod { ... }` blocks inside files — so the clause hangs off the
        // header and the operations parse as ordinary `FnDecl`s.
        if self.at(SyntaxKind::Provides) {
            self.parse_provides_clause();
        }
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
                SyntaxKind::Type => self.parse_type_alias_decl(),
                SyntaxKind::Newtype => self.parse_newtype_decl(),
                // Module-level `fn`s may be bodyless (abstract / intrinsic
                // signatures); see `parse_fn_decl`.
                SyntaxKind::Fn => self.parse_fn_decl(true),
                SyntaxKind::Trait => self.parse_trait_decl(),
                SyntaxKind::Impl => self.parse_impl_decl(),
                SyntaxKind::Const => self.parse_const_decl(),
                SyntaxKind::Effect => self.parse_effect_decl(),
                SyntaxKind::Test => self.parse_test_decl(),
                SyntaxKind::Actor => self.parse_actor_decl(),
                SyntaxKind::Operator => self.parse_operator_decl(),
                // `config { … }`: its head is a contextual word (`config_block.rs`).
                SyntaxKind::Ident if self.at_config_block() => self.parse_config_block(),
                // (`mod` is not a top-level item keyword: a `mod` token only
                // ever starts the file header — a provider module's `provides
                // Effect` clause hangs off that header (slice 28), and there
                // are no nested `mod { ... }` blocks — so a second `mod` in
                // the item loop is an unexpected token, handled by E0013.)
                _ => self.parse_top_level_unexpected(),
            }
        }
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
        if self.at(SyntaxKind::Composes) {
            self.parse_composes_clause();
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
        // Optional `= Expr` default value (records.md · field defaults). A field
        // that omits it is required at construction; one that supplies it fills
        // the slot when a literal leaves the field out (TY6 completeness). The
        // value reuses the Pratt expression parser; a missing RHS after `=` is
        // covered by the slice-10 E0048 ("expected expression"). The default
        // node lives as the field's expression child, read by
        // `RecordField::value()`.
        if self.at(SyntaxKind::Eq) {
            self.bump(); // consume `=`
            self.parse_expr(0);
        }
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
            if self.at_close_angle() {
                self.bump_close_angle();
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
                if !matches!(self.current(), SyntaxKind::Comma | SyntaxKind::RAngle)
                    && !self.at_close_angle()
                {
                    self.bump();
                }
            }
            // Optional `: TypeExpr` annotation: a **named lowercase
            // parameter** (`<size: Size>`, `<tag: Name>`) carries a declared
            // type that both fixes the parameter's kind and contributes a
            // same-named field to every implementing value (Q4 lock
            // 2026-05-29, docs/traits.md · "Named lowercase parameters").
            // The binder Ident stays a direct child of `GenericParams`; the
            // annotation is appended as a sibling `TypeExpr` so existing
            // binder readers are unaffected. A missing type after `:`
            // reuses E0019 from `parse_type_expr`.
            self.eat_trivia();
            if self.at(SyntaxKind::Colon) {
                self.bump(); // consume `:`
                self.parse_type_expr();
            }
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at_close_angle() {
                // Missing comma between params — emit E0020 (close
                // bracket expected) once and break, letting the outer
                // production recover.
                self.emit_error_at_cursor("E0020", "expected `>` to close generic list");
                break;
            }
        }
        self.builder.finish_node();
    }

    fn parse_composes_clause(&mut self) {
        self.builder.start_node(SyntaxKind::ComposesClause);
        self.bump(); // consume `composes`
        loop {
            if !self.expect(
                SyntaxKind::Ident,
                "E0021",
                "expected identifier in composes clause",
            ) {
                break;
            }
            // A composed trait may carry generic arguments
            // (`composes Collection<T, size>`, `composes Sized<T, size>`) —
            // the trait name's Ident stays a direct child and the
            // `GenericArgs` is appended as a sibling, mirroring how a
            // generic param's `: TypeExpr` annotation hangs off its binder.
            if self.at(SyntaxKind::LAngle) {
                self.parse_generic_args();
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
        // A `data` carries a `composes` clause exactly like a record:
        // `data TaskErr composes Error { ... }`. Per docs/types.md the
        // clause is carried onto each variant record during lowering (so
        // `composes Error` contributes the error header to every variant,
        // `composes Equals` derives field equality, ...). The parser only
        // captures the shape, reusing the record-side `parse_composes_clause`
        // verbatim; the per-variant distribution is a lowering concern, the
        // same way `data`-is-sugar leaves the surface form intact.
        if self.at(SyntaxKind::Composes) {
            self.parse_composes_clause();
        }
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
        // Optional turbofish slot pinning the variant's type-level
        // discriminator (`AdminRole::<Admin>`, variant-shape lock
        // 2026-05-29 in docs/types.md). Reuses the value-position
        // `::<T,…>` operator verbatim, so it composes with the positional
        // and named payload shapes below (`AdminGrant::<Admin>(Duration)`,
        // `UserGrant::<User> { apps: List<String, 8> }`).
        if self.at_turbofish_start() {
            self.parse_turbofish();
        }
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

    // Type-expression productions (`parse_type_expr` with `or`-unions,
    // `parse_type_path`, `parse_generic_args`) live in `type_expr.rs` so
    // this file stays under the per-file line cap (R3); see that module.
}

/// True iff `kind` can start a top-level declaration. The set is the
/// union of locked decl keywords; placeholder slices recognize the
/// same set so the synchronization rule is one table for the whole
/// parser.
const fn is_top_level_decl_start(kind: SyntaxKind) -> bool {
    // `Mod` is intentionally absent: a `mod` token only ever opens the file
    // header (with its optional slice-28 `provides Effect` clause), never a
    // top-level item — v1 has no nested `mod { ... }` blocks. Treating it as
    // a sync point would let a stray `mod` mid-file masquerade as a valid
    // resync target; instead it falls through to E0013 like any other
    // unexpected top-level token.
    matches!(
        kind,
        SyntaxKind::Record
            | SyntaxKind::Data
            | SyntaxKind::Type
            | SyntaxKind::Newtype
            | SyntaxKind::Fn
            | SyntaxKind::Const
            | SyntaxKind::Effect
            | SyntaxKind::Trait
            | SyntaxKind::Actor
            | SyntaxKind::Impl
            | SyntaxKind::Test
            | SyntaxKind::Operator
    )
}

pub(crate) const fn is_trivia(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace
            | SyntaxKind::Newline
            | SyntaxKind::LineComment
            | SyntaxKind::BlockComment
            | SyntaxKind::DocComment
            | SyntaxKind::ProseBlock
    )
}

mod actor_decl;
mod angle;
mod config_block;
mod const_decl;
mod effect_decl;
mod expr;
mod fn_decl;
mod if_expr;
mod impl_decl;
mod lambda;
mod match_expr;
mod name_slot;
mod operator_decl;
mod operator_table;
mod path;
mod pattern;
mod provides_clause;
mod record_expr;
mod stmt;
mod test_decl;
mod trait_decl;
mod type_decl;
mod type_expr;
mod while_stmt;

#[cfg(test)]
mod tests;
