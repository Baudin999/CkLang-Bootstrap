//! Slice-14 productions: `match` expression, arms, and `when` guards.
//!
//! Grammar (locked in `docs/impl/03-parser.md#slice-14-match`):
//!
//! ```text
//! MatchExpr  ::= match Expr { MatchArm* }
//! MatchArm   ::= Pattern WhenGuard? -> Expr ,?
//! WhenGuard  ::= when Expr
//! ```
//!
//! `MatchExpr` is wired in as a [`Self::parse_primary`] branch in
//! `expr.rs` so it composes with the slice-10 Pratt operators without a
//! second dispatch layer: `match x {} + 1` parses as `BinaryExpr(
//! MatchExpr, +, Literal)` for free. The trailing comma on each arm is
//! optional (and unused in the canonical formatter style from
//! `docs/syntax.md`) — same convention as record-field / param-list /
//! data-variant trailing commas elsewhere in the parser.
//!
//! Disambiguation:
//!
//! - The scrutinee is parsed via [`Self::parse_expr`] with `min_bp = 0`.
//!   `{` is not a postfix or infix operator in the slice-10 table, so
//!   the scrutinee parse stops cleanly at the body's opening brace —
//!   no lookahead needed to keep `match x { ... }` from collapsing into
//!   `match (x { ... })`.
//! - The arm-body expression terminates at the first non-infix token
//!   following its trailing primary. `,`, `}`, and any pattern-start
//!   token (the next arm's leading `Ident`/literal/`[`/`_`) are not
//!   infix operators, so a comma-less or trailing-comma arm list parses
//!   identically. One mechanism handles both styles.
//! - A [`SyntaxKind::TypeAssertPattern`] from slice 13 greedy-folds a
//!   trailing `: TypeExpr` into the pattern before the arm's `->` is
//!   reached. The doc example `s: String -> ...` therefore parses as
//!   `MatchArm(TypeAssertPattern(IdentPattern(s), TypeExpr(String)), ->, Expr)`.
//!
//! Recovery:
//!
//! - Missing `{` after the scrutinee → E0061 at the cursor; the match
//!   node closes without a body. The outer block recovery handles
//!   trailing junk via the slice-11 brace-balance scan.
//! - Missing `}` to close the body, or trailing-junk inside the body
//!   that the arm loop cannot consume → E0062 at the offending position;
//!   the offending token is wrapped in an [`SyntaxKind::Error`] node and
//!   the loop continues so multi-error recovery works.
//! - Missing `->` between pattern (+ optional guard) and arm body →
//!   E0063 via [`Self::expect`]; the body expression still parses so the
//!   downstream stages see a well-shaped arm.
//! - Missing expression after `when` or `->` → the generic E0048 from
//!   [`Self::parse_primary`]; no slot-specific code, mirroring how
//!   slice 12 / 13 handle the missing-RHS slot in `let` bindings.
//!
//! The `when` guard suffix listed in `docs/impl/03-parser.md#pattern-parsing`
//! lands here, not in slice 13: slice 13 had no caller for a guard
//! (let-bindings do not carry one), so the production was deferred
//! one slice to keep the grammar closed at every cascade step.
//!
//! Productions live in their own file so `expr.rs` stays focused on the
//! Pratt core and `lib.rs` stays under the architectural per-file line
//! cap (R3). The shared cursor / builder / diagnostic helpers on
//! [`Parser`] are reused unchanged.
//!
//! Diagnostic codes introduced by slice 14 (continuing the lexer-shared
//! `E000X` registry — see the table in the crate root docstring and
//! `docs/impl/03-parser.md`):
//!
//! - **E0061** — expected `{` to open match body.
//! - **E0062** — expected `}` to close match body.
//! - **E0063** — expected `->` in match arm.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;

use crate::Parser;
use crate::pattern::is_pattern_start;

impl Parser {
    /// Parse a `match` expression. Caller asserts the cursor is on the
    /// `match` keyword. Called from [`Self::parse_primary`] in `expr.rs`
    /// so a match expression composes with every slice-10 Pratt operator
    /// for free.
    pub(super) fn parse_match_expr(&mut self) {
        self.builder.start_node(SyntaxKind::MatchExpr);
        self.bump(); // consume `match`
        // Scrutinee. The `no_record_literal` restriction suppresses the
        // record-literal postfix so the parse stops at the body's opening
        // brace. The slice-11 block-as-primary form (`{ x }`) still works as
        // a scrutinee — it gets consumed as a primary (its body clears the
        // restriction), and the match body brace that follows is a separate
        // token.
        self.with_no_record_literal(|p| p.parse_expr(0));
        self.eat_trivia();
        if self.at(SyntaxKind::LBrace) {
            self.parse_match_body();
        } else {
            self.emit_error_at_cursor("E0061", "expected `{` to open match body");
        }
        self.builder.finish_node();
    }

    fn parse_match_body(&mut self) {
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0062", "expected `}` to close match body");
                return;
            }
            if is_pattern_start(self.current()) {
                self.parse_match_arm();
                continue;
            }
            // Stray token where an arm should start. Mirror the
            // record-body / field-pattern-list recovery: emit one
            // diagnostic at the offending token, wrap it in an Error
            // node, keep scanning so multi-error recovery works and the
            // loop is guaranteed to make progress.
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0062",
                "expected `}` to close match body",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
    }

    fn parse_match_arm(&mut self) {
        self.builder.start_node(SyntaxKind::MatchArm);
        self.parse_pattern();
        self.eat_trivia();
        if self.at(SyntaxKind::When) {
            self.parse_when_guard();
            self.eat_trivia();
        }
        self.expect(SyntaxKind::Arrow, "E0063", "expected `->` in match arm");
        self.parse_expr(0);
        // Optional trailing comma between arms — same convention as
        // record fields / params / data variants (no eat_trivia first;
        // trivia goes to the parent so the arm's span ends at its last
        // significant token).
        if self.at(SyntaxKind::Comma) {
            self.bump();
        }
        self.builder.finish_node();
    }

    fn parse_when_guard(&mut self) {
        self.builder.start_node(SyntaxKind::WhenGuard);
        self.bump(); // consume `when`
        self.parse_expr(0);
        self.builder.finish_node();
    }
}
