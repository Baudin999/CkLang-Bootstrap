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
//! **The iteration bound is mandatory (MA1.1, owner-locked
//! `decisions-scheduler-model.md` "Loops"):** the surface is `while<N> cond
//! { … }` — `while<N>` is the iterative twin of `rec<N>`, and there is NO
//! unbounded loop construct in the language (anything that wants to run
//! indefinitely is not a loop — it is a scheduled actor; a spinning
//! `while (true)` would burn the CPU down). The `< IntLit >` marker wraps
//! in a [`SyntaxKind::WhileBound`] node directly after the keyword,
//! mirroring [`SyntaxKind::RecBound`]'s shape and diagnostics
//! (`parse_rec_bound`, E0120–E0122). The bound slot is unambiguous: `<`
//! IMMEDIATELY after `while` opens the bound, so a bare `while x < 3 { … }`
//! condition never collides — it is simply the missing-bound error. The
//! bare-`while` error lives HERE in the parser (not the resolver) because
//! the bound is part of the `while` grammar itself — exactly as a missing
//! `rec` depth is E0120–E0122 grammar, not a later-stage check — and the
//! parser's cursor gives the sharpest span (the keyword's own statement).
//!
//! Diagnostic codes introduced by slice 22 + MA1.1 (continuing the
//! lexer-shared `E000X` registry — see the table in the crate root
//! docstring and `docs/impl/03-parser.md`):
//!
//! - **E0082** — expected `{` to open while-body.
//! - **E0123** — a bare `while` with no `<N>` bound (no unbounded loop
//!   exists; the bound is mandatory).
//! - **E0124** — missing integer iteration bound in `while<…>`.
//! - **E0125** — missing `>` to close the iteration bound `while<…>`.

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
        // The mandatory `<N>` iteration bound (MA1.1). A `<` directly after
        // the keyword opens the bound marker; its absence is the hard
        // bare-`while` error E0123 — recovery continues into the condition
        // so the rest of the loop still parses (and later stages stay
        // fail-soft on the missing bound).
        if self.at(SyntaxKind::LAngle) {
            self.parse_while_bound();
        } else {
            self.emit_error_at_cursor(
                "E0123",
                "a `while` loop must declare its iteration bound: `while<N>` — \
                 there is no unbounded loop; indefinite work is a scheduled actor \
                 (decisions-scheduler-model.md)",
            );
        }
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

    /// Parse the `< IntLit >` iteration-bound marker of a `while<N>`. Caller
    /// asserts the cursor is at `<`. Wraps `<`, the bound literal, and `>` in
    /// a [`SyntaxKind::WhileBound`] node so the resolver's lowering reads `N`
    /// back off it — the exact shape of [`Self::parse_rec_bound`]
    /// (`fn_decl.rs`, E0120–E0122), whose iterative twin this is. Each token
    /// is consumed unconditionally so the CST stays byte-complete and the
    /// condition still parses on a malformed marker.
    ///
    /// Diagnostics (MA1.1): a missing bound literal is **E0124**, a missing
    /// `>` is **E0125** — distinct slots, distinct codes, per the
    /// per-code stable-message rule. (A missing `<` never reaches here — that
    /// is the caller's bare-`while` E0123.)
    fn parse_while_bound(&mut self) {
        self.builder.start_node(SyntaxKind::WhileBound);
        self.bump(); // consume `<`
        self.expect(
            SyntaxKind::IntLit,
            "E0124",
            "expected an integer iteration bound in `while<…>`",
        );
        if self.at(SyntaxKind::RAngle) {
            self.bump(); // consume `>`
        } else {
            self.emit_error_at_cursor(
                "E0125",
                "expected `>` to close the iteration bound `while<…>`",
            );
        }
        self.builder.finish_node();
    }
}
