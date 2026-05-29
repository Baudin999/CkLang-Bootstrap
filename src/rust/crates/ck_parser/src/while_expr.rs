//! Slice-22 production: `while` as a value-producing primary
//! expression (returns `Unit`).
//!
//! Grammar (locked in `docs/impl/03-parser.md#slice-22-while`):
//!
//! ```text
//! WhileExpr ::= while Expr Block
//! ```
//!
//! Wired in as a [`Self::parse_primary`] branch in `expr.rs` so a
//! `while` composes with every slice-10 Pratt operator and slots into
//! call arguments / record-field values / let-RHS / return-expression
//! slots without a separate dispatch layer — `let _ = while c { step()
//! };` parses through the same primary slot as `if`, `match`, lambdas,
//! list / record literals, and blocks. The *value* is `Unit`, but the
//! *syntactic slot* is uniform: a misuse like `let x: Int = while ...`
//! is a type-checker concern, not a parser concern. One mechanism, one
//! slot, four call sites (`if` / `while` / `match` / lambda).
//!
//! Disambiguation — every slot relies on existing mechanisms:
//!
//! - **Condition** — [`Self::parse_expr`] with `min_bp = 0`. `{` is not
//!   in the slice-10 postfix / infix tables, so the condition parse
//!   stops cleanly at the body's opening brace without lookahead. This
//!   is the same trick that keeps the slice-14 [`MatchExpr`] scrutinee,
//!   the slice-16 [`ForStmt`] iterable, and the slice-21 [`IfExpr`]
//!   condition brace-free.
//! - **Body** — [`Self::parse_block`] from slice 11. Block-bodied
//!   uniform with `if`-then / `match`-arms / `for`-body / `fn`-body —
//!   there is no brace-less single-expression form for `while` in v0.
//!
//! No trailing-branch slot exists: a `while` is its own terminator (the
//! loop exits when the condition becomes false). A stray `else` after a
//! `while` body therefore falls out at the surrounding parser level the
//! same way a stray `else` after any non-`if` block does (E0048 or
//! recovery sync).
//!
//! Recovery is per-slot via [`Self::expect`]-shaped emit:
//!
//! - **Missing `{` to open the body** — E0082 at the cursor. The
//!   [`WhileExpr`] closes without a body; the surrounding block's
//!   brace-balance scan handles cleanup. Mirrors [`IfExpr`]'s E0080,
//!   [`MatchExpr`]'s E0061, and [`ForStmt`]'s E0071 at the same slot,
//!   with a distinct code because the slot's grammatical role is
//!   distinct (while-body vs if-body vs match-body vs for-body).
//! - **Malformed condition expression** — owned by [`Self::parse_expr`]
//!   / [`Self::parse_primary`]'s existing E0048; no slot-specific code.
//! - **Malformed body** — owned by [`Self::parse_block`]'s existing
//!   E0036; no slot-specific code, mirroring how [`MatchExpr`] /
//!   [`ForStmt`] / [`IfExpr`] delegate body diagnostics to the inner
//!   production.
//!
//! Block-loop progress is guaranteed: [`Self::parse_while_expr`]
//! consumes the leading `while` token unconditionally before any
//! slot-specific recovery, so the surrounding Pratt loop always sees
//! forward motion even on a malformed conditional.
//!
//! Productions live in their own file so `expr.rs` stays focused on the
//! Pratt core and `lib.rs` stays under the architectural per-file line
//! cap (R3). The shared cursor / builder / diagnostic helpers on
//! [`Parser`] are reused unchanged.
//!
//! Diagnostic codes introduced by slice 22 (continuing the lexer-shared
//! `E000X` registry — see the table in the crate root docstring and
//! `docs/impl/03-parser.md`):
//!
//! - **E0082** — expected `{` to open while-body.

use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    /// Parse a `while` expression. Caller asserts the cursor is on the
    /// `while` keyword. Called from [`Self::parse_primary`] in `expr.rs`
    /// so the `while` expression composes with every slice-10 Pratt
    /// operator for free.
    pub(super) fn parse_while_expr(&mut self) {
        self.builder.start_node(SyntaxKind::WhileExpr);
        self.bump(); // consume `while`
        // Condition. The `no_record_literal` restriction suppresses the
        // record-literal postfix so the parse stops at the body brace — the
        // same mechanism the match scrutinee (slice 14), for-loop iterable
        // (slice 16), and if-condition (slice 21) use.
        self.with_no_record_literal(|p| p.parse_expr(0));
        self.eat_trivia();
        if self.at(SyntaxKind::LBrace) {
            self.parse_block();
        } else {
            self.emit_error_at_cursor("E0082", "expected `{` to open while-body");
        }
        self.builder.finish_node();
    }
}
