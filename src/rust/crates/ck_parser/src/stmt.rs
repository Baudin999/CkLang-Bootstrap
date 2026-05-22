//! Slice-12 productions: block-internal statements.
//!
//! The grammar (locked in `docs/syntax.md#statements`) is
//!
//! ```text
//! Block    ::= { Stmt* Expr? }
//! Stmt     ::= LetStmt | ExprStmt
//! LetStmt  ::= let Ident (: TypeExpr)? = Expr ;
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
//! The binding slot is a bare [`SyntaxKind::Ident`] in slice 12; pattern
//! binders arrive in slice 13 per the cascade locked 2026-05-21
//! (`expressions → blocks → statements → patterns → match → catch/defer/
//! return/assert → for`). Until then, destructuring `let (x, y) = ...`
//! parses as a let with a missing binding name plus a stray paren-expr.
//!
//! Productions live in their own file so `fn_decl.rs` stays under the
//! architectural per-file line cap (R3). The shared cursor / builder /
//! diagnostic helpers on [`Parser`] are reused unchanged.
//!
//! Diagnostic codes introduced by slice 12 (continuing the lexer-shared
//! `E000X` registry — see the table in the crate root docstring and
//! `docs/impl/03-parser.md`):
//!
//! - **E0053** — expected binding name (identifier) after `let`.
//! - **E0054** — expected `=` in let binding.
//! - **E0055** — expected `;` to terminate statement.

use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    /// Parse a `let` binding statement. Caller asserts the cursor is on
    /// the `let` keyword.
    ///
    /// Grammar (slice 12):
    ///
    /// ```text
    /// LetStmt ::= let Ident (: TypeExpr)? = Expr ;
    /// ```
    ///
    /// Recovery is intentionally permissive: each slot uses `expect`
    /// (which emits a zero-width `Error` node and a diagnostic on a
    /// miss, then continues) so a malformed `let` still produces a
    /// well-shaped `LetStmt` covering whatever the user typed. The
    /// per-slot diagnostic codes (E0053 / E0054 / E0055) name the
    /// specific missing piece; the surrounding block loop keeps making
    /// progress because `let` itself is always consumed.
    pub(super) fn parse_let_stmt(&mut self) {
        self.builder.start_node(SyntaxKind::LetStmt);
        self.bump(); // consume `let`
        self.expect(
            SyntaxKind::Ident,
            "E0053",
            "expected binding name (identifier) after `let`",
        );
        // Optional type annotation: `: TypeExpr`. parse_type_expr emits
        // E0019 if no identifier follows the `:`; we don't gate on a
        // distinct code because the slot's grammatical role (type
        // reference) is identical to the other parse_type_expr call sites.
        if self.at(SyntaxKind::Colon) {
            self.bump();
            self.parse_type_expr();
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
