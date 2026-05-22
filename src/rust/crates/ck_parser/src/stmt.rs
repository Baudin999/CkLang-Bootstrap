//! Slice-12 productions: block-internal statements. Slice 13 generalized
//! the [`SyntaxKind::LetStmt`] binding slot from a bare `Ident` to a full
//! [`crate::Parser::parse_pattern`], folding the previously separate
//! `: TypeExpr` annotation into a top-level
//! [`SyntaxKind::TypeAssertPattern`]. Slice 15 adds the four
//! keyword-introduced statement forms — `catch`, `defer`, `return`,
//! `assert` — per the dependency cascade locked 2026-05-21
//! ([`docs/impl/03-parser.md#expression-parsing`]). Slice 16 adds the
//! `for` loop, closing the cascade.
//!
//! The grammar (locked in `docs/syntax.md#statements`) is
//!
//! ```text
//! Block       ::= { Stmt* Expr? }
//! Stmt        ::= LetStmt | ExprStmt
//!               | CatchStmt | DeferStmt | ReturnStmt | AssertStmt   -- slice 15
//!               | ForStmt                                            -- slice 16
//! LetStmt     ::= let Pattern = Expr ;          -- slice 13
//! ExprStmt    ::= Expr ;
//! CatchStmt   ::= catch ( Pattern ) Block       -- slice 15
//! DeferStmt   ::= defer Expr ;                  -- slice 15
//! ReturnStmt  ::= return Expr? ;                -- slice 15
//! AssertStmt  ::= assert ( Expr ) ;             -- slice 15
//! ForStmt     ::= for Pattern in Expr Block     -- slice 16
//! ```
//!
//! The block loop ([`crate::Parser::parse_block_body`] in `fn_decl.rs`)
//! dispatches on the cursor: a recognized statement keyword (`let`,
//! `catch`, `defer`, `return`, `assert`, `for`) enters its production
//! directly; anything else is parsed as an expression. The
//! post-expression token decides retroactively whether that expression
//! was a statement (`;` follows) or the block's trailing-expression
//! slot (`}` follows) — the checkpoint mechanism wraps the prior
//! expression in `ExprStmt` only on the statement branch, so the
//! bare-expression CST shape from slice 11 is unchanged when the block
//! has a trailing expression.
//!
//! Statement-terminator uniformity: every statement except [`CatchStmt`]
//! and [`ForStmt`] ends with `;`. Both exceptions are block-bodied — the
//! closing `}` is the terminator, mirroring `fn`/`impl`/`trait`
//! declarations, and the doc examples in [`docs/errors.md`] /
//! [`docs/syntax.md#loops`] show no trailing `;` after the body.
//! `ReturnStmt`'s expression slot is the only optional one (bare
//! `return;` is shorthand for `return ();` in `-> Unit` functions per
//! [`docs/syntax.md#statements`]); the other forms delegate any
//! missing-expression diagnostic to [`Parser::parse_primary`] (which
//! emits E0048).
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
//! - **E0055** — expected `;` to terminate statement (shared by
//!   `LetStmt`, `ExprStmt`, `DeferStmt`, `ReturnStmt`, `AssertStmt` —
//!   the grammatical role of the slot is the same at every call site).
//!
//! Slice 15 adds five new codes:
//!
//! - **E0064** — expected `(` after `assert`.
//! - **E0065** — expected `)` to close assert.
//! - **E0066** — expected `(` after `catch`.
//! - **E0067** — expected `)` to close catch binder.
//! - **E0068** — expected `{` to open catch body.
//!
//! Slice 16 adds three new codes:
//!
//! - **E0069** — expected pattern after `for`.
//! - **E0070** — expected `in` after for-loop pattern.
//! - **E0071** — expected `{` to open for-loop body.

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

    /// Parse a `catch` statement. Caller asserts the cursor is on the
    /// `catch` keyword.
    ///
    /// Grammar (slice 15):
    ///
    /// ```text
    /// CatchStmt ::= catch ( Pattern ) Block
    /// ```
    ///
    /// The binder slot reuses [`Self::parse_pattern`] from slice 13 —
    /// the canonical form `e: Err<T>` parses as a
    /// [`SyntaxKind::TypeAssertPattern`] for free (the slice-13 greedy
    /// `: TypeExpr` suffix folds before the closing `)`). The body slot
    /// reuses [`Self::parse_block`] from slice 11. The trailing `}` of
    /// the block is the statement terminator — no `;`, mirroring how
    /// `fn`/`impl`/`trait` declarations terminate at their closing
    /// brace and matching the doc examples in `docs/errors.md`.
    ///
    /// Recovery is per-slot via [`Self::expect`]: a missing `(` /
    /// pattern / `)` / `{` emits a slot-specific diagnostic but the
    /// remaining slots still parse so downstream stages see a
    /// well-shaped `CatchStmt`. The pattern slot fires E0056 from
    /// [`Self::parse_pattern_primary`] if the binder is malformed (no
    /// slot-specific code — the slot's grammatical role is just
    /// "pattern", same as elsewhere); the body slot fires E0068 if `{`
    /// is missing, then [`Self::parse_block`] handles its own internal
    /// recovery.
    pub(super) fn parse_catch_stmt(&mut self) {
        self.builder.start_node(SyntaxKind::CatchStmt);
        self.bump(); // consume `catch`
        self.expect(SyntaxKind::LParen, "E0066", "expected `(` after `catch`");
        self.parse_pattern();
        self.expect(
            SyntaxKind::RParen,
            "E0067",
            "expected `)` to close catch binder",
        );
        if self.at(SyntaxKind::LBrace) {
            self.parse_block();
        } else {
            self.emit_error_at_cursor("E0068", "expected `{` to open catch body");
        }
        self.builder.finish_node();
    }

    /// Parse a `defer` statement. Caller asserts the cursor is on the
    /// `defer` keyword.
    ///
    /// Grammar (slice 15):
    ///
    /// ```text
    /// DeferStmt ::= defer Expr ;
    /// ```
    ///
    /// The expression slot uses [`Self::parse_expr`] with `min_bp = 0`,
    /// so any expression (including the slice-11 block-as-primary
    /// `{ ... }` form, which is how multi-statement defer bodies are
    /// written) is accepted. The trailing `;` keeps the statement
    /// terminator rule uniform with [`Self::parse_let_stmt`]. A missing
    /// expression after `defer` is named by E0048 (from
    /// [`Self::parse_primary`]); a missing `;` is named by E0055.
    pub(super) fn parse_defer_stmt(&mut self) {
        self.builder.start_node(SyntaxKind::DeferStmt);
        self.bump(); // consume `defer`
        self.parse_expr(0);
        self.expect(
            SyntaxKind::Semicolon,
            "E0055",
            "expected `;` to terminate statement",
        );
        self.builder.finish_node();
    }

    /// Parse a `return` statement. Caller asserts the cursor is on the
    /// `return` keyword.
    ///
    /// Grammar (slice 15):
    ///
    /// ```text
    /// ReturnStmt ::= return Expr? ;
    /// ```
    ///
    /// The expression slot is optional: `return;` is the bare-return
    /// shorthand for `return ();` per
    /// [`docs/syntax.md#statements`]. The grammar disambiguates with
    /// one peek — a `;` immediately after `return` is the bare form;
    /// anything else parses an expression. First-return-wins semantics
    /// are a resolver / interpreter concern; the parser only captures
    /// the syntactic shape. A missing `;` is named by E0055.
    pub(super) fn parse_return_stmt(&mut self) {
        self.builder.start_node(SyntaxKind::ReturnStmt);
        self.bump(); // consume `return`
        if !self.at(SyntaxKind::Semicolon) {
            self.parse_expr(0);
        }
        self.expect(
            SyntaxKind::Semicolon,
            "E0055",
            "expected `;` to terminate statement",
        );
        self.builder.finish_node();
    }

    /// Parse an `assert` statement. Caller asserts the cursor is on the
    /// `assert` keyword.
    ///
    /// Grammar (slice 15):
    ///
    /// ```text
    /// AssertStmt ::= assert ( Expr ) ;
    /// ```
    ///
    /// The parentheses are mandatory per [`docs/assert.md`] — `assert`
    /// is a keyword, not a function call, but the surface mirrors a
    /// call shape so the predicate sits inside parens. The hint slot
    /// (`assert(p, "explanation")`), the type-narrowing recognizer, and
    /// the soft/hard policy are deferred to later compiler stages —
    /// the parser only captures the syntactic shape. A missing
    /// expression inside the parens is named by E0048; a missing `;`
    /// is named by E0055.
    pub(super) fn parse_assert_stmt(&mut self) {
        self.builder.start_node(SyntaxKind::AssertStmt);
        self.bump(); // consume `assert`
        self.expect(SyntaxKind::LParen, "E0064", "expected `(` after `assert`");
        self.parse_expr(0);
        self.expect(SyntaxKind::RParen, "E0065", "expected `)` to close assert");
        self.expect(
            SyntaxKind::Semicolon,
            "E0055",
            "expected `;` to terminate statement",
        );
        self.builder.finish_node();
    }

    /// Parse a `for` loop. Caller asserts the cursor is on the `for`
    /// keyword.
    ///
    /// Grammar (slice 16):
    ///
    /// ```text
    /// ForStmt ::= for Pattern in Expr Block
    /// ```
    ///
    /// The binder slot reuses [`Self::parse_pattern`] from slice 13;
    /// the iterable slot reuses [`Self::parse_expr`] from slice 10 (and
    /// stops cleanly at the body brace because `{` is not in the
    /// slice-10 postfix / infix tables, exactly like the
    /// `parse_match_expr` scrutinee in slice 14); the body slot reuses
    /// [`Self::parse_block`] from slice 11. The trailing `}` of the
    /// block is the statement terminator — no `;`, mirroring how
    /// [`Self::parse_catch_stmt`] and `fn` / `impl` / `trait`
    /// declarations terminate at their closing brace.
    ///
    /// Slice 16 closes the parser cascade locked 2026-05-21
    /// (`expressions → blocks → statements → patterns → match →
    /// catch/defer/return/assert → for` — see
    /// `docs/impl/03-parser.md#expression-parsing`). Every piece is a
    /// reuse: no new pattern shape, no new expression form, no new
    /// block shape. The production adds three diagnostic codes
    /// (E0069..E0071) and one dispatch branch in
    /// [`Self::try_parse_stmt_keyword`].
    ///
    /// Recovery is per-slot via [`Self::expect`]: a missing pattern,
    /// missing `in`, or missing `{` emits a slot-specific diagnostic
    /// but the remaining slots still parse so downstream stages see a
    /// well-shaped `ForStmt`. The pattern slot follows the slice-12
    /// `let` precedent: a non-pattern-start token emits the
    /// slot-specific E0069 directly (so the generic E0056 from
    /// [`Self::parse_pattern_primary`] does not also fire); a
    /// pattern-start token hands off to [`Self::parse_pattern`], which
    /// owns its own slot-internal diagnostics.
    pub(super) fn parse_for_stmt(&mut self) {
        self.builder.start_node(SyntaxKind::ForStmt);
        self.bump(); // consume `for`
        if is_pattern_start(self.current()) {
            self.parse_pattern();
        } else {
            self.emit_error_at_cursor("E0069", "expected pattern after `for`");
        }
        self.expect(
            SyntaxKind::In,
            "E0070",
            "expected `in` after for-loop pattern",
        );
        self.parse_expr(0);
        self.eat_trivia();
        if self.at(SyntaxKind::LBrace) {
            self.parse_block();
        } else {
            self.emit_error_at_cursor("E0071", "expected `{` to open for-loop body");
        }
        self.builder.finish_node();
    }
}
