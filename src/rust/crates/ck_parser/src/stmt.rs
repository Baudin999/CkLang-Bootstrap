//! Slice-12 productions: block-internal statements. Slice 13 generalizes
//! the [`SyntaxKind::LetStmt`] binding slot from a bare `Ident` to a full
//! [`crate::Parser::parse_pattern`], folding the previously separate
//! `: TypeExpr` annotation into a top-level
//! [`SyntaxKind::TypeAssertPattern`].
//!
//! The grammar (locked in `docs/syntax.md#statements`) is
//!
//! ```text
//! Block    ::= { Stmt* Expr? }
//! Stmt     ::= LetStmt | ExprStmt
//! LetStmt  ::= let Pattern = Expr ;            -- slice 13
//! ExprStmt ::= Expr ;
//! ```
//!
//! The block loop ([`crate::Parser::parse_block_body`] in `fn_decl.rs`)
//! dispatches on the cursor: a `let` keyword enters [`Parser::parse_let_stmt`];
//! anything else is parsed as an expression. The post-expression token
//! decides retroactively whether that expression was a statement (`;`
//! follows) or the block's trailing-expression slot (`}` follows) — the
//! checkpoint mechanism wraps the prior expression in `ExprStmt` only on
//! the statement branch, so the bare-expression CST shape from slice 11
//! is unchanged when the block has a trailing expression.
//!
//! Slice 13 (patterns) collapsed two slots into one: the slice-12
//! `Ident (: TypeExpr)?` shape is now `Pattern`, where the type
//! annotation is a [`SyntaxKind::TypeAssertPattern`] wrapper. The
//! diagnostic codes for the slot stay stable (E0053..E0055); only
//! E0053's message broadened to "expected pattern after `let`" — the
//! slot's grammatical role didn't change, only the accepted shape.
//!
//! Productions live in their own file so `fn_decl.rs` stays under the
//! architectural per-file line cap (R3). The shared cursor / builder /
//! diagnostic helpers on [`Parser`] are reused unchanged.
//!
//! Diagnostic codes introduced by slice 12 (continuing the lexer-shared
//! `E000X` registry — see the table in the crate root docstring and
//! `docs/impl/03-parser.md`):
//!
//! - **E0053** — expected pattern after `let` (slice 13 broadened the
//!   message from "expected binding name (identifier)").
//! - **E0054** — expected `=` in let binding.
//! - **E0055** — expected `;` to terminate statement.

use ck_lex::SyntaxKind;

use crate::Parser;
use crate::pattern::is_pattern_start;

impl Parser {
    /// Parse a `let` binding statement. Caller asserts the cursor is on
    /// the `let` keyword.
    ///
    /// Grammar (slice 13):
    ///
    /// ```text
    /// LetStmt ::= let Pattern = Expr ;
    /// ```
    ///
    /// The slice-12 `: TypeExpr` annotation slot is now folded into the
    /// pattern grammar — `let x: Int = 5;` parses as a [`LetStmt`]
    /// containing a [`SyntaxKind::TypeAssertPattern`] over an
    /// [`SyntaxKind::IdentPattern`]. One mechanism (type-asserting
    /// patterns) instead of two.
    ///
    /// Recovery is intentionally permissive: each slot uses `expect`
    /// (which emits a zero-width `Error` node and a diagnostic on a
    /// miss, then continues) so a malformed `let` still produces a
    /// well-shaped `LetStmt` covering whatever the user typed. The
    /// per-slot diagnostic codes (E0053 / E0054 / E0055) name the
    /// specific missing piece; the surrounding block loop keeps making
    /// progress because `let` itself is always consumed.
    ///
    /// E0053 fires *here* (not from [`Self::parse_pattern`]) so the
    /// message is slot-specific ("expected pattern *after `let`*"
    /// vs the generic "expected pattern" E0056 the pattern parser
    /// emits at other call sites). The guard
    /// [`is_pattern_start`] decides between the two: a non-pattern
    /// start token means the slot is empty and E0053 owns the
    /// diagnostic; a pattern start token hands off to
    /// [`Self::parse_pattern`], which emits its own slot-internal
    /// diagnostics if the pattern body is malformed.
    pub(super) fn parse_let_stmt(&mut self) {
        self.builder.start_node(SyntaxKind::LetStmt);
        self.bump(); // consume `let`
        if is_pattern_start(self.current()) {
            self.parse_pattern();
        } else {
            self.emit_error_at_cursor("E0053", "expected pattern after `let`");
        }
        self.expect(SyntaxKind::Eq, "E0054", "expected `=` in let binding");
        self.parse_expr(0);
        self.expect(
            SyntaxKind::Semicolon,
            "E0055",
            "expected `;` to terminate statement",
        );
        self.builder.finish_node();
    }
}
