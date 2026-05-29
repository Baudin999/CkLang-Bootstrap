//! Slice-21 production: `if` / `else` as a value-producing primary
//! expression.
//!
//! Grammar (locked in `docs/impl/03-parser.md#slice-21-if`):
//!
//! ```text
//! IfExpr     ::= if Expr Block ElseBranch?
//! ElseBranch ::= else (IfExpr | Block)
//! ```
//!
//! Wired in as a [`Self::parse_primary`] branch in `expr.rs` so an `if`
//! composes with every slice-10 Pratt operator and slots into call
//! arguments / record-field values / let-RHS / return-expression slots
//! without a separate dispatch layer — `let x = if c { 1 } else { 2 };`
//! and `fn f(c) -> Int { if c { 1 } else { 2 } + n }` both parse
//! through the same primary slot as `match`, lambdas, list / record
//! literals, and blocks.
//!
//! Disambiguation — every slot relies on existing mechanisms:
//!
//! - **Condition** — [`Self::parse_expr`] with `min_bp = 0`. `{` is not
//!   in the slice-10 postfix / infix tables, so the condition parse
//!   stops cleanly at the then-branch's opening brace without lookahead.
//!   This is exactly the same trick that keeps the [`MatchExpr`]
//!   scrutinee and the [`ForStmt`] iterable brace-free (see
//!   `match_expr.rs` and `stmt.rs`). One mechanism, three call sites.
//! - **Then-branch** — [`Self::parse_block`] from slice 11. Block-bodied
//!   uniform with `match`-arms / `for`-body / `fn`-body — there is no
//!   brace-less single-expression form for `if` in v0.
//! - **Else-branch** — peek past trivia. If the next non-trivia token is
//!   [`SyntaxKind::Else`], open an [`SyntaxKind::ElseBranch`] node and
//!   dispatch on the token after `else`:
//!     - [`SyntaxKind::If`] → recurse into [`Self::parse_if_expr`],
//!       which produces a nested [`SyntaxKind::IfExpr`]. This is how
//!       `else if c { ... }` falls out for free — no special
//!       `ElseIfBranch` kind; arbitrary-depth chains are just nested
//!       `IfExpr` children.
//!     - [`SyntaxKind::LBrace`] → [`Self::parse_block`] for the final
//!       else-block.
//!     - anything else → E0081 at the cursor; the [`ElseBranch`] closes
//!       without a body, the outer recovery handles the rest.
//!
//! `else` without a leading `if` is intentionally invalid: the token is
//! only meaningful as the trailing branch of an `IfExpr`. A bare `else`
//! at expression position falls into [`Self::parse_primary`]'s "no
//! primary" arm and emits the generic E0048; this is the same treatment
//! `when` gets outside a match-arm slot.
//!
//! Recovery is per-slot via [`Self::expect`]-shaped emit:
//!
//! - **Missing `{` to open the then-branch** — E0080 at the cursor; the
//!   `IfExpr` closes without a body, the surrounding block's
//!   brace-balance scan handles cleanup. Mirrors [`MatchExpr`]'s E0061
//!   and [`ForStmt`]'s E0071 at the same slot, with a distinct code
//!   because the slot's grammatical role is distinct (if-body vs
//!   match-body vs for-body).
//! - **Missing `{` or `if` after `else`** — E0081 at the cursor; the
//!   [`ElseBranch`] closes without a body. The trailing token (the one
//!   that wasn't `{` or `if`) stays unconsumed so the outer recovery can
//!   re-enter on a recognized construct.
//! - **Malformed condition expression** — owned by [`Self::parse_expr`]
//!   / [`Self::parse_primary`]'s existing E0048; no slot-specific code.
//! - **Malformed then-branch / else-block body** — owned by
//!   [`Self::parse_block`]'s existing E0036; no slot-specific code,
//!   mirroring how [`MatchExpr`] / [`ForStmt`] delegate their body
//!   diagnostics to the inner production.
//!
//! Block-loop progress is guaranteed: [`Self::parse_if_expr`] consumes
//! the leading `if` token unconditionally before any slot-specific
//! recovery, so the surrounding Pratt loop always sees forward motion
//! even on a malformed conditional.
//!
//! Productions live in their own file so `expr.rs` stays focused on the
//! Pratt core and `lib.rs` stays under the architectural per-file line
//! cap (R3). The shared cursor / builder / diagnostic helpers on
//! [`Parser`] are reused unchanged.
//!
//! Diagnostic codes introduced by slice 21 (continuing the lexer-shared
//! `E000X` registry — see the table in the crate root docstring and
//! `docs/impl/03-parser.md`):
//!
//! - **E0080** — expected `{` to open if-body.
//! - **E0081** — expected `{` or `if` after `else`.

use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    /// Parse an `if` expression. Caller asserts the cursor is on the
    /// `if` keyword. Called from [`Self::parse_primary`] in `expr.rs` so
    /// the `if` expression composes with every slice-10 Pratt operator
    /// for free.
    pub(super) fn parse_if_expr(&mut self) {
        self.builder.start_node(SyntaxKind::IfExpr);
        self.bump(); // consume `if`
        // Condition. The `no_record_literal` restriction suppresses the
        // record-literal postfix so the parse stops at the then-branch brace
        // — `{` is read as the body, not a record literal on the condition.
        // The same restriction guards the match scrutinee and for-loop
        // iterable. One mechanism, three call sites.
        self.with_no_record_literal(|p| p.parse_expr(0));
        self.eat_trivia();
        if self.at(SyntaxKind::LBrace) {
            self.parse_block();
        } else {
            self.emit_error_at_cursor("E0080", "expected `{` to open if-body");
            self.builder.finish_node();
            return;
        }
        self.eat_trivia();
        if self.at(SyntaxKind::Else) {
            self.parse_else_branch();
        }
        self.builder.finish_node();
    }

    /// Parse the trailing `else` branch of an [`Self::parse_if_expr`].
    /// Caller asserts the cursor is on the `else` keyword.
    fn parse_else_branch(&mut self) {
        self.builder.start_node(SyntaxKind::ElseBranch);
        self.bump(); // consume `else`
        self.eat_trivia();
        match self.current() {
            SyntaxKind::If => self.parse_if_expr(),
            SyntaxKind::LBrace => self.parse_block(),
            _ => {
                self.emit_error_at_cursor("E0081", "expected `{` or `if` after `else`");
            }
        }
        self.builder.finish_node();
    }
}
