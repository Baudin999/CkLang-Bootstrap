#![forbid(unsafe_code)]

//! Predictive recursive-descent parser. Design rationale in
//! `docs/impl/03-parser.md`.
//!
//! Slice 3 implemented `ModuleHeader`. Slice 5 adds a top-level item
//! loop after the header plus the `RecordDecl` production (with a
//! minimal `TypeExpr` / `TypePath` / generic-list grammar). All other
//! locked top-level keywords (`fn`, `data`, `const`, `effect`, `trait`,
//! `test`, `actor`, `impl`) ship as placeholder parsers: they consume
//! the keyword, brace-balance to the next top-level synchronization
//! token, and emit an E0012 diagnostic so downstream stages can skip
//! the region without losing parse coverage. The infrastructure
//! (cursor, trivia skipping, builder, sync-set) is generic over the
//! production set, so later slices replace placeholders without
//! re-touching the cursor.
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
                // Locked-but-not-yet-implemented decl keywords. Each
                // recognizes its leading keyword and skips to the next
                // synchronization point via brace balance. The full
                // production replaces the placeholder in a later slice.
                SyntaxKind::Fn
                | SyntaxKind::Data
                | SyntaxKind::Const
                | SyntaxKind::Effect
                | SyntaxKind::Trait
                | SyntaxKind::Test
                | SyntaxKind::Actor
                | SyntaxKind::Impl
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

#[cfg(test)]
mod tests {
    use super::*;
    use ck_lex::lex;

    fn parse_str(src: &str) -> ParseOutput {
        parse(FileId(0), lex(FileId(0), src))
    }

    #[test]
    fn empty_file_emits_e0009() {
        let out = parse_str("");
        assert_eq!(out.tree.kind, SyntaxKind::SourceFile);
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0009");
    }

    #[test]
    fn happy_path_mod_header() {
        let out = parse_str("mod Foo\n");
        assert!(out.diagnostics.is_empty());
        // SourceFile contains one ModuleHeader child plus trailing trivia.
        let header = out
            .tree
            .children
            .iter()
            .find_map(|c| match c {
                ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::ModuleHeader => Some(n),
                _ => None,
            })
            .expect("ModuleHeader child");
        assert_eq!(header.span.start, BytePos(0));
        assert_eq!(header.span.end, BytePos(7));
    }

    #[test]
    fn mod_without_name_emits_e0010() {
        let out = parse_str("mod\n");
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(codes, vec!["E0010"]);
    }

    #[test]
    fn non_mod_first_token_emits_e0009() {
        let out = parse_str("fn foo\n");
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(codes, vec!["E0009"]);
    }

    #[test]
    fn lexer_diagnostics_pass_through() {
        // `1e10` is E0008 from the lexer (exponent notation is not in v0);
        // the parser still runs and emits E0009 because the file doesn't
        // start with `mod`. Both codes must surface together.
        let out = parse_str("1e10\n");
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"E0008"));
        assert!(codes.contains(&"E0009"));
    }

    #[test]
    fn leading_trivia_does_not_block_mod_recognition() {
        let out = parse_str("// banner\n\nmod Bar\n");
        assert!(out.diagnostics.is_empty());
    }

    #[test]
    fn tree_is_byte_complete() {
        // Every input byte should be covered by some token (node or
        // trivia) under SourceFile. Verify by walking the tree.
        let src = "mod Foo\n";
        let out = parse_str(src);
        let covered = covered_bytes(&out.tree);
        assert_eq!(covered, src.len());
    }

    #[test]
    fn record_simple_parses_cleanly() {
        let out = parse_str("mod M\nrecord Point { x: Int, y: Int }\n");
        assert!(
            out.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            out.diagnostics
        );
        let rec = find_first(&out.tree, SyntaxKind::RecordDecl).expect("RecordDecl");
        let fields: Vec<_> = rec
            .children
            .iter()
            .filter_map(|c| match c {
                ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::RecordField => Some(n),
                _ => None,
            })
            .collect();
        assert_eq!(fields.len(), 2);
    }

    #[test]
    fn record_with_generics_and_traits_clause_parses() {
        let out =
            parse_str("mod M\nrecord Pair<A, B> traits Show, Equals { first: A, second: B, }\n");
        assert!(
            out.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            out.diagnostics
        );
        let rec = find_first(&out.tree, SyntaxKind::RecordDecl).expect("RecordDecl");
        assert!(find_first(rec, SyntaxKind::GenericParams).is_some());
        assert!(find_first(rec, SyntaxKind::TraitsClause).is_some());
    }

    #[test]
    fn record_field_with_path_and_generic_args() {
        let out = parse_str("mod M\nrecord U { friends: List<Net::Host>, }\n");
        assert!(
            out.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            out.diagnostics
        );
        let rec = find_first(&out.tree, SyntaxKind::RecordDecl).expect("RecordDecl");
        let field = find_first(rec, SyntaxKind::RecordField).expect("RecordField");
        let ty = find_first(field, SyntaxKind::TypeExpr).expect("TypeExpr");
        assert!(find_first(ty, SyntaxKind::GenericArgs).is_some());
    }

    #[test]
    fn record_missing_name_emits_e0014() {
        let out = parse_str("mod M\nrecord { x: Int }\n");
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"E0014"), "codes={codes:?}");
    }

    #[test]
    fn record_missing_open_brace_emits_e0015() {
        let out = parse_str("mod M\nrecord Foo\nrecord Bar { y: Int }\n");
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"E0015"), "codes={codes:?}");
        // Recovery: the second record decl should still parse cleanly.
        let recs: Vec<_> = out
            .tree
            .children
            .iter()
            .filter_map(|c| match c {
                ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::RecordDecl => Some(n),
                _ => None,
            })
            .collect();
        assert_eq!(recs.len(), 2);
    }

    #[test]
    fn record_unterminated_body_emits_e0016() {
        let out = parse_str("mod M\nrecord Foo { x: Int\n");
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"E0016"), "codes={codes:?}");
    }

    #[test]
    fn record_field_missing_colon_emits_e0018() {
        let out = parse_str("mod M\nrecord Foo { x Int }\n");
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"E0018"), "codes={codes:?}");
    }

    #[test]
    fn placeholder_decl_emits_e0012_and_recovers() {
        // `fn` is locked-but-unimplemented in this slice. The placeholder
        // skips the construct and the following `record` still parses.
        let out = parse_str("mod M\nfn foo() { let x = 1 }\nrecord Bar { y: Int }\n");
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"E0012"), "codes={codes:?}");
        let recs: Vec<_> = out
            .tree
            .children
            .iter()
            .filter_map(|c| match c {
                ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::RecordDecl => Some(n),
                _ => None,
            })
            .collect();
        assert_eq!(recs.len(), 1);
    }

    #[test]
    fn top_level_unexpected_token_emits_e0013_and_recovers() {
        let out = parse_str("mod M\n42\nrecord Bar { y: Int }\n");
        let codes: Vec<_> = out.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"E0013"), "codes={codes:?}");
        assert!(find_first(&out.tree, SyntaxKind::RecordDecl).is_some());
    }

    #[test]
    fn record_tree_is_byte_complete() {
        let src = "mod M\nrecord Pair<A, B> traits Show { first: A, second: B }\n";
        let out = parse_str(src);
        assert!(
            out.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            out.diagnostics
        );
        let covered = covered_bytes(&out.tree);
        assert_eq!(covered, src.len());
    }

    fn find_first(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
        for child in &node.children {
            if let ck_syntax::SyntaxChild::Node(n) = child {
                if n.kind == kind {
                    return Some(n);
                }
                if let Some(found) = find_first(n, kind) {
                    return Some(found);
                }
            }
        }
        None
    }

    fn covered_bytes(node: &SyntaxNode) -> usize {
        let mut total = 0usize;
        for child in &node.children {
            match child {
                ck_syntax::SyntaxChild::Node(n) => total += covered_bytes(n),
                ck_syntax::SyntaxChild::Token(t) => {
                    total += t.span.end.to_usize() - t.span.start.to_usize();
                }
            }
        }
        total
    }

    #[test]
    fn parsed_cst_round_trips_to_input() {
        // The lossless-CST contract: walking the parser's tree and
        // concatenating every token's source slice must equal the input
        // bytes. Sources cover happy paths, error-recovery paths, and
        // each major production a parser slice has introduced so far.
        for src in [
            "mod Foo\n",
            "  // leading\nmod Bar\n",
            "mod Foo\nrecord R { x: Int, y: Int }\n",
            "mod Foo\nrecord R<T> { x: T }\n",
            // missing-mod-header recovery wraps the whole file in Error,
            // but the tokens themselves must still cover every byte.
            "fn x = 3.14\n",
            // unterminated string emits E0003 + Error token; round-trip
            // must still hold because the Error token spans the bad run.
            "mod Foo\nlet s = \"oops\nx\n",
        ] {
            let out = parse_str(src);
            let rendered = ck_syntax::cst_to_source(&out.tree, src);
            assert_eq!(
                rendered, src,
                "CST round-trip failed for source {src:?}\n  rendered: {rendered:?}",
            );
        }
    }
}
