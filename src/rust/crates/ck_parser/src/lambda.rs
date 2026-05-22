//! Slice-17 production: lambda expressions (`(params) => body`).
//!
//! Grammar (locked in `docs/impl/03-parser.md#slice-17-lambda`):
//!
//! ```text
//! LambdaExpr      ::= LambdaParamList => Expr
//! LambdaParamList ::= ( ( LambdaParam (, LambdaParam)* ,? )? )
//! LambdaParam     ::= Ident
//! ```
//!
//! Parameter type annotations (`(x: String) => ...`) are not in v0 —
//! [`docs/syntax.md#lambda-syntax`] states the design is undecided and the
//! parser infers from context. Slice 17 therefore parses bare-Ident params
//! only; a `:` inside the param list emits the generic stray-token
//! recovery via E0074, leaving the future annotation slot open.
//!
//! Wired as a [`Parser::parse_primary`] branch in `expr.rs` so a lambda
//! composes with every slice-10 Pratt operator (`(x) => x + 1` is one
//! `LambdaExpr` whose body is a `BinaryExpr`; `f((x) => x)` is a
//! `CallExpr` whose argument is a `LambdaExpr`). The block-as-primary
//! form from slice 11 covers the multi-statement body case
//! (`(p) => { let bytes = File::read(p); parse(bytes) }`) for free —
//! there is no second body-grammar rule.
//!
//! ## Disambiguation: `(` opens what?
//!
//! A leading `(` in expression position can mean three things, all locked
//! before slice 17:
//!
//! - **Lambda parameters** — `(x) =>`, `() =>`, `(x, y) =>`, `(x,) =>`.
//! - **Parenthesized expression** — `(1 + 2)`, `(foo)`.
//! - **Call argument list** — postfix slot, e.g. the second `(` in
//!   `f(x)`.
//!
//! The call case is handled by the slice-10 postfix loop and never enters
//! [`Parser::parse_primary`], so the primary slot only has to decide
//! between **lambda** and **paren-expression**. The decision is a
//! single-shot, non-consuming, paren-balanced scan from the `(` to its
//! matching `)`, followed by one peek at the next non-trivia token:
//!
//! - If that token is [`SyntaxKind::FatArrow`] (`=>`) → lambda.
//! - Otherwise → paren expression.
//!
//! This stretches the parser's "two-token lookahead" budget — the scan is
//! O(token-length-of-the-param-list) — but does **not** introduce
//! backtracking: nothing is consumed, no node is opened, no diagnostic is
//! emitted during the peek. The scan terminates at the matching `)` or at
//! EOF (whichever comes first); a malformed expression like `(x` simply
//! falls through to the paren-expression branch, which emits its existing
//! E0049 recovery — no new failure mode.
//!
//! The lambda case enters [`Parser::parse_lambda_expr`] with the cursor
//! still on the leading `(`, so the production owns the full
//! `( ... ) =>` consumption and the [`Parser::parse_paren_expr`] code
//! path is untouched.
//!
//! ## Recovery
//!
//! - **Stray token in the param list** (e.g. `(x: Type) =>` — annotation
//!   not in v0) — E0074 at the offending position, the token is wrapped
//!   in an [`SyntaxKind::Error`] node, the loop continues so multi-error
//!   recovery works. The terminating `)` and `=>` still consume cleanly.
//! - **Missing `)` to close the param list** — E0073 at the cursor.
//!   Reaching this branch from the lambda path is rare (the disambiguator
//!   already saw a balanced `)`), but the diagnostic is owned by the
//!   lambda slot so the surrounding block recovery has a slot-specific
//!   code to surface.
//! - **Missing `=>`** — E0072 via [`Parser::expect`]; the body expression
//!   still parses so downstream stages see a well-shaped lambda. (In
//!   practice the disambiguator only enters the lambda branch when `=>`
//!   was seen, so this code surfaces on programs with intervening trivia
//!   or mid-edit source where the scan and the consumer disagree about
//!   what's "next.")
//! - **Missing body expression** — the generic E0048 from
//!   [`Parser::parse_primary`]; no slot-specific code, mirroring how the
//!   slice-15 `defer`/`assert` slots delegate missing-RHS diagnostics to
//!   the expression parser.
//!
//! Cursor progress is guaranteed: [`Parser::parse_lambda_expr`] consumes
//! the leading `(` unconditionally before any slot-specific recovery, so
//! the surrounding Pratt loop always sees forward motion even on a
//! malformed lambda.
//!
//! Productions live in their own file so `expr.rs` stays focused on the
//! Pratt core and `lib.rs` stays under the architectural per-file line
//! cap (R3). The shared cursor / builder / diagnostic helpers on
//! [`Parser`] are reused unchanged.
//!
//! Diagnostic codes introduced by slice 17 (continuing the lexer-shared
//! `E000X` registry — see the table in the crate root docstring and
//! `docs/impl/03-parser.md`):
//!
//! - **E0072** — expected `=>` in lambda.
//! - **E0073** — expected `)` to close lambda parameters.
//! - **E0074** — expected parameter name (identifier) or `)` in lambda
//!   parameters.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;

use crate::Parser;
use crate::is_trivia;

impl Parser {
    /// Non-consuming peek: does the upcoming `(` open a lambda parameter
    /// list rather than a parenthesized expression? Walks the raw token
    /// vector with paren-balance until the matching `)` is found, then
    /// looks at the next non-trivia token. Returns false if EOF arrives
    /// before the balance closes (the paren-expression branch then owns
    /// the malformed input via its existing E0049 recovery).
    ///
    /// The caller asserts `self.current() == LParen`. The cursor is left
    /// untouched — the function does not consume or emit anything.
    pub(super) fn at_lambda_start(&self) -> bool {
        // Find the index of the leading `(` in the raw token vector.
        // `current()` peeks past trivia, so the cursor may sit on
        // whitespace — walk forward until the first `(` to anchor the
        // scan.
        let mut idx = self.cursor;
        while let Some(tok) = self.tokens.get(idx) {
            if !is_trivia(tok.kind) {
                break;
            }
            idx += 1;
        }
        let Some(tok) = self.tokens.get(idx) else {
            return false;
        };
        debug_assert_eq!(tok.kind, SyntaxKind::LParen);
        idx += 1;
        let mut depth: u32 = 1;
        while let Some(tok) = self.tokens.get(idx) {
            match tok.kind {
                SyntaxKind::LParen => depth = depth.saturating_add(1),
                SyntaxKind::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        // Peek the next non-trivia token after the
                        // matching `)`.
                        idx += 1;
                        while let Some(next) = self.tokens.get(idx) {
                            if !is_trivia(next.kind) {
                                return next.kind == SyntaxKind::FatArrow;
                            }
                            idx += 1;
                        }
                        return false;
                    }
                }
                SyntaxKind::Eof => return false,
                _ => {}
            }
            idx += 1;
        }
        false
    }

    /// Parse a lambda expression. Caller asserts the cursor is on the
    /// leading `(` and that [`Self::at_lambda_start`] has already
    /// confirmed a `=>` follows the matching `)`.
    pub(super) fn parse_lambda_expr(&mut self) {
        self.builder.start_node(SyntaxKind::LambdaExpr);
        self.parse_lambda_param_list();
        self.eat_trivia();
        self.expect(SyntaxKind::FatArrow, "E0072", "expected `=>` in lambda");
        self.parse_expr(0);
        self.builder.finish_node();
    }

    fn parse_lambda_param_list(&mut self) {
        self.builder.start_node(SyntaxKind::LambdaParamList);
        self.bump(); // consume `(`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RParen) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0073", "expected `)` to close lambda parameters");
                break;
            }
            if self.at(SyntaxKind::Ident) {
                self.parse_lambda_param();
            } else {
                // Stray token inside the param list (e.g. an in-progress
                // `: TypeExpr` annotation, a stray punctuation, etc.).
                // Mirror the param-list / record-body recovery: emit one
                // diagnostic at the offending token, wrap it in an Error
                // node, keep scanning so multi-error recovery works and
                // the loop is guaranteed to make progress.
                let span = self.cursor_span();
                self.diagnostics.push(Diagnostic::error(
                    "E0074",
                    "expected parameter name (identifier) or `)` in lambda parameters",
                    span,
                ));
                self.builder.start_node(SyntaxKind::Error);
                self.bump();
                self.builder.finish_node();
                continue;
            }
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::RParen) {
                self.emit_error_at_cursor("E0073", "expected `)` to close lambda parameters");
                break;
            }
        }
        self.builder.finish_node();
    }

    fn parse_lambda_param(&mut self) {
        self.builder.start_node(SyntaxKind::LambdaParam);
        self.bump(); // consume the binder Ident (validated by caller)
        self.builder.finish_node();
    }
}
