//! The `config` block — the project's typed configuration (owner rulings,
//! 2026-09-29; `docs/12-init.md`).
//!
//! ```text
//! ConfigBlock   ::= Ident '{' ( ( ConfigEntry | ConfigBinding ) ','? )* '}'
//! ConfigEntry   ::= Ident ':' Expr            -- a field of `record Config`
//! ConfigBinding ::= Path '<' '-' Path         -- `Effect <- Provider`
//! Path          ::= Ident ( '::' Ident )*     -- `console::Terminal`
//! ```
//!
//! One production serves both places a block is written: a top-level item of
//! `project.ck` (entered from the ordinary item loop) and the whole of a
//! `config.{env}.ck` ([`parse_config`]). The two entry kinds are told apart by
//! the token after the leading path: `:` opens a fixed key, `<` a provider
//! binding (the lexer has no `<-` token, so it arrives as `<` `-`, the same
//! window `ck_driver::config` used to scan for). Either side of a binding may
//! be qualified, `compiler::Sources <- compiler::FileSystem`, the spelling a
//! folder's modules take (`docs/02-programs.md`).
//!
//! **The head word is contextual.** The parser holds no source text, so it
//! recognizes a block by its SHAPE, `Ident {` at top level, which no other item
//! starts with. Whether that identifier is `config` is checked by the loader,
//! which has the text (`ck_load::config`), the way an operator's fixity word is
//! checked by the settle rather than here. A comma after an entry is optional,
//! matching `tree-sitter-cklang`'s `config_binding`.
//!
//! Codes: **E0149** (an entry is neither shape), **E0150** (no provider name
//! after `<-`), **E0151** (the block never closes).

use ck_diag::Diagnostic;
use ck_lex::{LexOutput, SyntaxKind};
use ck_span::FileId;

use crate::{ParseOutput, Parser, standard_operator_table};

/// Parse a whole `config.{env}.ck`: zero or more config blocks and nothing
/// else. It carries no `mod` header, because an environment file configures
/// the project rather than declaring a module (the loader keeps it out of the
/// module closure). Anything that does not open a block is **E0013**, the
/// top-level code, and recovery skips to the next block.
#[must_use]
pub fn parse_config(file: FileId, lex_out: LexOutput) -> ParseOutput {
    let mut parser = Parser::new(file, lex_out, standard_operator_table().clone());
    parser.builder.start_node(SyntaxKind::SourceFile);
    loop {
        parser.eat_trivia();
        if parser.at_eof() {
            break;
        }
        if parser.at_config_block() {
            parser.parse_config_block();
        } else {
            let span = parser.cursor_span();
            parser.diagnostics.push(Diagnostic::error(
                "E0013",
                "unexpected token in a config file (expected `config { … }`)",
                span,
            ));
            parser.builder.start_node(SyntaxKind::Error);
            parser.bump();
            while !parser.at_eof() && !parser.at_config_block() {
                parser.bump();
            }
            parser.builder.finish_node();
        }
    }
    parser.eat_trivia();
    if let Some(tok) = parser.tokens.get(parser.cursor)
        && tok.kind == SyntaxKind::Eof
    {
        parser.cursor += 1;
    }
    parser.finish()
}

impl Parser {
    /// Whether the cursor opens a config block: `Ident {` at item level.
    pub(super) fn at_config_block(&self) -> bool {
        self.at(SyntaxKind::Ident) && self.nth(1) == SyntaxKind::LBrace
    }

    pub(super) fn parse_config_block(&mut self) {
        self.builder.start_node(SyntaxKind::ConfigBlock);
        self.bump(); // the head word; `ck_load::config` checks it reads `config`
        self.bump(); // `{`
        loop {
            match self.current() {
                SyntaxKind::RBrace => {
                    self.bump();
                    break;
                }
                SyntaxKind::Eof => {
                    self.emit_error_at_cursor("E0151", "expected `}` to close the config block");
                    break;
                }
                SyntaxKind::Ident if self.nth(1) == SyntaxKind::Colon => self.parse_config_entry(),
                SyntaxKind::Ident if self.at_config_binding() => self.parse_config_binding(),
                _ => {
                    let span = self.cursor_span();
                    self.diagnostics.push(Diagnostic::error(
                        "E0149",
                        "expected a config entry: `key: value` or `Effect <- Provider`",
                        span,
                    ));
                    // One diagnostic per malformed entry: skip to the next
                    // separator or the closing brace.
                    self.builder.start_node(SyntaxKind::Error);
                    self.bump();
                    while !matches!(
                        self.current(),
                        SyntaxKind::Comma | SyntaxKind::RBrace | SyntaxKind::Eof
                    ) {
                        self.bump();
                    }
                    self.builder.finish_node();
                }
            }
            if self.at(SyntaxKind::Comma) {
                self.bump();
            }
        }
        self.builder.finish_node();
    }

    /// `key: Expr` — the value is an ordinary expression; what it must denote
    /// is the schema's business (`record Config`), not the grammar's.
    fn parse_config_entry(&mut self) {
        self.builder.start_node(SyntaxKind::ConfigEntry);
        self.bump(); // key
        self.bump(); // `:`
        self.parse_expr(0);
        self.builder.finish_node();
    }

    /// Whether the cursor opens `Path <`: a binding, not a key.
    fn at_config_binding(&self) -> bool {
        let mut k = 0;
        while self.nth(k + 1) == SyntaxKind::Colon2 && self.nth(k + 2) == SyntaxKind::Ident {
            k += 2;
        }
        self.nth(k + 1) == SyntaxKind::LAngle
    }

    /// `Ident ( :: Ident )*`, the cursor on its head `Ident`.
    fn bump_config_path(&mut self) {
        self.bump();
        while self.at(SyntaxKind::Colon2) && self.nth(1) == SyntaxKind::Ident {
            self.bump(); // `::`
            self.bump(); // segment
        }
    }

    /// `Effect <- Provider`.
    fn parse_config_binding(&mut self) {
        self.builder.start_node(SyntaxKind::ConfigBinding);
        self.bump_config_path(); // effect
        self.bump(); // `<`
        if self.at(SyntaxKind::Minus) {
            self.bump(); // `-`
            if self.at(SyntaxKind::Ident) {
                self.bump_config_path(); // provider
            } else {
                self.emit_error_at_cursor("E0150", "expected a provider name after `<-`");
            }
        } else {
            self.emit_error_at_cursor("E0150", "expected `<-` and a provider name");
        }
        self.builder.finish_node();
    }
}
