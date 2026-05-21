#![forbid(unsafe_code)]

//! Predictive recursive-descent parser. Design rationale in
//! `docs/impl/03-parser.md`.
//!
//! Slice 3 implements one production end-to-end: `SourceFile` → optional
//! trivia → `ModuleHeader` (`mod` `Ident`) → trailing trivia. The
//! infrastructure beneath it (token cursor, trivia skipping, builder
//! driving, diagnostic emission, error-node recovery) is generic over the
//! production set, so later slices add productions without re-touching
//! the cursor.
//!
//! Parser-level diagnostic codes:
//!
//! | Code  | Meaning                                                       |
//! |-------|---------------------------------------------------------------|
//! | E0009 | file must start with `mod <Name>` header                      |
//! | E0010 | expected identifier after `mod`                               |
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
        } else if !self.at_eof() {
            // The file has content but doesn't start with `mod`.
            // Emit one diagnostic at the offending token; consume the
            // rest of the file as an Error node so trivia and tokens
            // are preserved losslessly.
            self.parse_missing_mod_header_error();
        } else {
            // Empty file (only trivia + Eof). Still an E0009 — the doc
            // says every file must start with `mod`.
            self.emit_error_at_cursor("E0009", "file must start with `mod <Name>` header");
        }

        // Drain remaining trivia + any tokens past the first production
        // so the CST is byte-complete. Slice 3 only handles the single
        // module-header production; subsequent productions land later.
        self.drain_remaining_tokens();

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
        self.drain_remaining_tokens();
        self.builder.finish_node();
    }

    fn drain_remaining_tokens(&mut self) {
        // Consume everything except the trailing Eof; Eof itself is
        // synthetic and not part of the CST.
        while let Some(tok) = self.tokens.get(self.cursor).copied() {
            if tok.kind == SyntaxKind::Eof {
                self.cursor += 1;
                break;
            }
            self.builder.token(tok);
            self.cursor += 1;
        }
    }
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
}
