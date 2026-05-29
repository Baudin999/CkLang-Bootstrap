//! Slice-10 productions: the Pratt expression core; slice 11 wires it
//! into `parse_block` and adds `Block` as a primary. Slice 18 adds the
//! list-literal branch (`[a, b, c]`, `[]`) as a primary; slice 19 adds
//! the record-literal branch (`R { x: 1, y: 2 }`) as a conditional
//! postfix; slice 20 adds the indexing branch (`Receiver [ Expr ]`) as a
//! postfix alongside `.` and `(...)`; slice 21 adds the `if Expr Block`
//! / `else (IfExpr | Block)` branch as a primary (production lives in
//! `if_expr.rs`); slice 22 adds the `while Expr Block` branch as a
//! primary (production lives in `while_expr.rs`); slice 23 adds the
//! infix range branch (`..` exclusive, `..=` inclusive) at the
//! post-arithmetic tier — wrapped under a distinct [`RangeExpr`] node
//! instead of [`BinaryExpr`] so the AST projection's `lo()` / `hi()` /
//! `inclusive()` accessors don't share a node kind with the generic
//! binary-op shape; slice 24 lifts the slice-10 turbofish guard on
//! [`PathExpr`] — `Ident ::<TypeExpr,*>` now parses as a `Turbofish`
//! tail on the preceding segment, with the inner type-argument list
//! reusing the slice-5 `GenericArgs` production verbatim.
//!
//! Grammar (locked in `docs/impl/03-parser.md#expression-parsing`):
//!
//! ```text
//! Expr     ::= Pratt over Primary with the binding-power table in 03-parser.md
//! Primary  ::= Literal | PathExpr | ParenExpr | UnaryExpr | Block
//!            | LambdaExpr | MatchExpr | ListExpr
//! PathExpr ::= Segment (:: Segment)*
//!              Segment ::= Ident Turbofish?
//!              Turbofish ::= :: < TypeExpr (, TypeExpr)* ,? >    -- slice 24
//! ParenExpr::= ( Expr )
//! UnaryExpr::= - Expr                   (numeric negation only in slice 10)
//! ListExpr ::= [ ( Expr (, Expr)* ,? )? ]    -- slice 18
//! Postfix  ::= . Ident | ArgList | RecordExprFieldList | IndexBracket
//!                                            -- slice 19 adds `{`; slice 20 adds `[`
//! ArgList  ::= ( ( Expr (, Expr)* ,? )? )
//! IndexBracket ::= [ Expr ]              -- slice 20
//! ```
//!
//! Block-as-primary (slice 11): a brace-delimited expression evaluates to
//! the implicit return of its trailing expression. Wiring blocks through
//! the same primary slot as literals / paths / parens means a nested
//! block (`{ { 1 } }`) and a `fn` body share one production and one CST
//! shape — exactly the uniformity the four-symbol grammar asks for.
//!
//! Boolean-keyword operators (`and`, `or`, `not`, `is`, `is not`) are
//! intentionally **not** part of the table: their precedence relative to
//! arithmetic, comparison, and themselves is undecided in syntax.md, so the
//! parser emits E0047 on sight and bails out of the expression rather than
//! commit to a precedence the design hasn't locked.
//!
//! Productions live in their own file so `lib.rs` stays under the
//! architectural per-file line cap (R3). The shared cursor / builder /
//! diagnostic helpers on [`crate::Parser`] are reused unchanged.
//!
//! ## Test entry point
//!
//! [`parse_expression`] remains the slice-10 unit-test seam for parsing
//! a single bare expression without threading through a declaration. The
//! production-level path (`fn` bodies → blocks → expressions) becomes
//! the dominant caller from slice 11 onward.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;
use ck_syntax::Checkpoint;

use crate::Parser;

#[cfg(test)]
use crate::ParseOutput;
#[cfg(test)]
use ck_lex::LexOutput;
#[cfg(test)]
use ck_span::FileId;

/// Slice-10 test entry: parse a single expression as the body of a
/// synthetic `SourceFile`. Used by the parser test suite; the real
/// program-level entry remains [`crate::parse`].
///
/// Test-only: the production path enters expressions through `Block`
/// bodies (slice 11+), so this helper has no non-test caller and is
/// gated behind `#[cfg(test)]` to keep the `cargo build --lib` warning
/// count at zero per the user's "warnings are a migration state, not a
/// steady state" rule.
#[cfg(test)]
#[must_use]
pub(crate) fn parse_expression(file: FileId, lex_out: LexOutput) -> ParseOutput {
    let mut parser = Parser::new(file, lex_out);
    parser.parse_expression_top();
    parser.finish()
}

impl Parser {
    /// Entry used by the slice-10 test seam: wrap a single expression in
    /// a `SourceFile` root, drain trailing trivia, and stash any
    /// unconsumed tokens under an `Error` node so the CST remains
    /// byte-complete. Recovery here is intentionally minimal — the
    /// declaration-level recovery story handles trailing junk once
    /// expressions appear in `Block` bodies (slice 11+).
    #[cfg(test)]
    pub(crate) fn parse_expression_top(&mut self) {
        self.builder.start_node(SyntaxKind::SourceFile);
        self.eat_trivia();
        if !self.at_eof() {
            self.parse_expr(0);
        }
        self.eat_trivia();
        if !self.at_eof() {
            self.builder.start_node(SyntaxKind::Error);
            while !self.at_eof() {
                self.bump();
            }
            self.builder.finish_node();
        }
        // Synthetic Eof is not part of the CST — same convention as
        // parse_source_file.
        if let Some(tok) = self.tokens.get(self.cursor)
            && tok.kind == SyntaxKind::Eof
        {
            self.cursor += 1;
        }
    }

    /// Pratt loop. Parses a primary, then folds postfix and binary
    /// operators into it as long as their left-binding power meets
    /// `min_bp`. Right-recursive on the RHS of binary operators.
    ///
    /// The checkpoint mechanism lets a binary operator retroactively
    /// wrap the LHS in a `BinaryExpr` node once we know one is needed.
    pub(crate) fn parse_expr(&mut self, min_bp: u8) {
        let cp = self.builder.checkpoint();
        self.parse_primary();
        self.parse_postfix_loop(cp);
        loop {
            let op = self.current();
            if is_bool_keyword_op(op) {
                let span = self.cursor_span();
                self.diagnostics.push(Diagnostic::error(
                    "E0047",
                    "boolean-keyword operator requires parentheses (precedence not yet decided)",
                    span,
                ));
                break;
            }
            // `with` — record copy-override / projection (docs/records.md).
            // A low-precedence left-associative infix: the left operand is
            // the target shape, the right operand supplies field values.
            // The right operand is either a `{ field: value }` literal
            // (override form) or any expression (projection source, e.g.
            // `{}::<Admin> with u`). Left-assoc binding power `(10, 11)`
            // keeps it looser than every arithmetic / comparison operator
            // and lets `(Q {} with p) with { tag: "x" }` chain.
            if op == SyntaxKind::With {
                if WITH_BP.0 < min_bp {
                    break;
                }
                self.builder.start_node_at(cp, SyntaxKind::WithExpr);
                self.bump(); // consume `with`
                if self.at(SyntaxKind::LBrace) && self.at_record_expr_start() {
                    let rhs = self.builder.checkpoint();
                    self.parse_record_expr(rhs);
                } else {
                    self.parse_expr(WITH_BP.1);
                }
                self.builder.finish_node();
                self.parse_postfix_loop(cp);
                continue;
            }
            let Some((l_bp, r_bp)) = infix_binding_power(op) else {
                break;
            };
            if l_bp < min_bp {
                break;
            }
            // Slice 23: `..` / `..=` wrap under [`SyntaxKind::RangeExpr`]
            // instead of the generic `BinaryExpr`. Same Pratt mechanics,
            // distinct node kind so the AST projection exposes range-
            // specific accessors without rediscriminating on the operator
            // token. Every other infix in the table is a generic binary.
            self.builder.start_node_at(cp, infix_node_kind(op));
            self.bump(); // consume operator
            self.parse_expr(r_bp);
            self.builder.finish_node();
            self.parse_postfix_loop(cp);
        }
    }

    /// Parse a primary expression and emit exactly one child into the
    /// current frame — a literal/path/paren/unary node on success, or
    /// an `Error` node on failure so the checkpoint mechanism always
    /// has something to wrap.
    fn parse_primary(&mut self) {
        match self.current() {
            SyntaxKind::IntLit
            | SyntaxKind::FloatLit
            | SyntaxKind::StringLit
            | SyntaxKind::CharLit
            | SyntaxKind::TrueKw
            | SyntaxKind::FalseKw => {
                let tok_kind = self.current();
                self.builder.start_node(SyntaxKind::Literal);
                self.bump();
                // **Numeric-literal turbofish** (TY3) — `8::<I32>`, `3.14::<F64>`.
                // The universal explicit-pin syntax from
                // [inference.md · turbofish](../../../../docs/impl/type-system/inference.md#turbofish-the-universal-explicit-pin)
                // attaches at the five sites: generic call, variant
                // reference, empty list / map, **numeric literal**. Only
                // numeric literal kinds accept it — `true::<I32>` or
                // `"x"::<I32>` would be a typing nonsense, and rejecting
                // them at the parser keeps later stages from re-checking
                // the same rule. A stray `::<` after a non-numeric literal
                // falls through to the outer postfix / path-loop recovery.
                if matches!(tok_kind, SyntaxKind::IntLit | SyntaxKind::FloatLit)
                    && self.at_turbofish_start()
                {
                    self.parse_turbofish();
                }
                self.builder.finish_node();
            }
            SyntaxKind::Ident => self.parse_path_expr(),
            SyntaxKind::LParen => {
                // Disambiguate lambda (`( params? ) =>`) from a
                // parenthesized expression with a non-consuming paren-
                // balanced scan. See `lambda.rs` for the rationale.
                if self.at_lambda_start() {
                    self.parse_lambda_expr();
                } else {
                    self.parse_paren_expr();
                }
            }
            SyntaxKind::LBrace if self.at_empty_literal_turbofish() => {
                self.parse_empty_literal_turbofish();
            }
            SyntaxKind::LBrace => self.parse_block(),
            SyntaxKind::LBracket => self.parse_list_expr(),
            SyntaxKind::Match => self.parse_match_expr(),
            SyntaxKind::If => self.parse_if_expr(),
            SyntaxKind::While => self.parse_while_expr(),
            SyntaxKind::Minus => self.parse_unary_expr(),
            SyntaxKind::Not => {
                // Boolean keyword in prefix position — precedence
                // undecided. Emit E0047, consume the `not` under an
                // Error node so the checkpoint has a child and we make
                // progress, and continue. The follow-up token (if any
                // primary) parses as a sibling under the outer frame.
                let span = self.cursor_span();
                self.diagnostics.push(Diagnostic::error(
                    "E0047",
                    "boolean-keyword operator requires parentheses (precedence not yet decided)",
                    span,
                ));
                self.builder.start_node(SyntaxKind::Error);
                self.bump();
                self.builder.finish_node();
            }
            _ => {
                let span = self.cursor_span();
                self.diagnostics
                    .push(Diagnostic::error("E0048", "expected expression", span));
                // Empty Error node so the checkpoint mechanism still
                // wraps something predictable; do NOT consume the
                // offending token here — the caller (or outer recovery)
                // decides whether to skip it.
                self.builder.start_node(SyntaxKind::Error);
                self.builder.finish_node();
            }
        }
    }

    /// `Segment (:: Segment)*` in value position, where each segment is
    /// `Ident Turbofish?` (the optional `Turbofish` carries the value-
    /// position type-argument list — see `parse_turbofish` below).
    /// Slice 24 added the turbofish branch: on `::<`, the production
    /// wraps `:: <TypeExpr,*>` in a [`SyntaxKind::Turbofish`] node and
    /// keeps going — `List::<String>::new` parses as one [`SyntaxKind::PathExpr`]
    /// with an embedded `Turbofish` between the second and third
    /// segments. Disambiguation is local: the parser only looks one
    /// non-trivia token ahead of `::` to choose turbofish-vs-path-step,
    /// matching the rule locked in
    /// [syntax.md#disambiguating--from-comparison](../../../../docs/syntax.md#disambiguating--from-comparison).
    ///
    /// `pub(super)` so the slice-13 pattern parser (`pattern.rs`) can
    /// reuse it for [`SyntaxKind::ConsPattern`] heads: a constructor
    /// pattern's path has the same shape as a value-position path
    /// (turbofish included), and re-implementing the production would
    /// split the grammatical contract across two files.
    pub(super) fn parse_path_expr(&mut self) {
        self.builder.start_node(SyntaxKind::PathExpr);
        self.bump(); // leading Ident (validated by caller)
        if self.at_turbofish_start() {
            self.parse_turbofish();
        }
        loop {
            if !self.at(SyntaxKind::Colon2) {
                break;
            }
            // After consuming any turbofish on the previous segment, a
            // `::<` here would be a second turbofish without an
            // intervening ident — disallowed. Break and let outer
            // recovery handle the stray `::<`.
            if self.nth(1) == SyntaxKind::LAngle {
                break;
            }
            self.bump(); // consume `::`
            if !self.expect(SyntaxKind::Ident, "E0052", "expected identifier after `::`") {
                break;
            }
            if self.at_turbofish_start() {
                self.parse_turbofish();
            }
        }
        self.builder.finish_node();
    }

    /// True iff the cursor sits on the two-token turbofish opener
    /// (`::` immediately followed by `<`, modulo trivia). Used by
    /// [`Self::parse_path_expr`] and by the pattern parser to keep one
    /// lookahead rule across value and pattern positions.
    pub(super) fn at_turbofish_start(&self) -> bool {
        self.at(SyntaxKind::Colon2) && self.nth(1) == SyntaxKind::LAngle
    }

    /// `:: < TypeExpr (, TypeExpr)* ,? >` — value-position type-argument
    /// list. The leading `::` is consumed unconditionally (the caller
    /// has verified it via [`Self::at_turbofish_start`]); the bracketed
    /// payload is delegated to the existing [`Self::parse_generic_args`]
    /// helper so the type-argument shape stays in one place. The wrapper
    /// [`SyntaxKind::Turbofish`] gives the AST projection a single
    /// accessor per segment without rediscriminating tokens at the
    /// `PathExpr` level.
    pub(super) fn parse_turbofish(&mut self) {
        self.builder.start_node(SyntaxKind::Turbofish);
        self.bump(); // consume `::`
        self.parse_generic_args();
        self.builder.finish_node();
    }

    /// Non-consuming peek: is the upcoming `{` an **empty-literal
    /// turbofish** (`{}::<T>`) rather than a block? The universal turbofish
    /// pins an empty record / map literal's type
    /// ([inference.md · turbofish](../../../../docs/impl/type-system/inference.md#turbofish-the-universal-explicit-pin),
    /// `{}::<Admin> with u` in the Roles corpus). True iff the brace is
    /// immediately followed (modulo trivia) by `}` then a `::<` turbofish
    /// opener. A bare `{}` with no turbofish stays a [`SyntaxKind::Block`],
    /// preserving the empty-block shape.
    pub(super) fn at_empty_literal_turbofish(&self) -> bool {
        debug_assert_eq!(self.current(), SyntaxKind::LBrace);
        // `{` `}` `::` `<` as the next four non-trivia tokens.
        self.nth(1) == SyntaxKind::RBrace
            && self.nth(2) == SyntaxKind::Colon2
            && self.nth(3) == SyntaxKind::LAngle
    }

    /// Parse `{}::<T,…>` — an empty record / map literal pinned by a
    /// turbofish. Reuses [`SyntaxKind::RecordExpr`] with an empty
    /// [`SyntaxKind::RecordExprFieldList`] plus the shared `Turbofish`
    /// child, so the existing record-literal AST projection walks it
    /// unchanged. Caller has verified the shape via
    /// [`Self::at_empty_literal_turbofish`].
    fn parse_empty_literal_turbofish(&mut self) {
        self.builder.start_node(SyntaxKind::RecordExpr);
        self.builder.start_node(SyntaxKind::RecordExprFieldList);
        self.bump(); // consume `{`
        self.eat_trivia();
        self.bump(); // consume `}`
        self.builder.finish_node(); // RecordExprFieldList
        self.parse_turbofish(); // `::<T,…>`
        self.builder.finish_node(); // RecordExpr
    }

    fn parse_paren_expr(&mut self) {
        self.builder.start_node(SyntaxKind::ParenExpr);
        self.bump(); // consume `(`
        // Inside parentheses the record-literal restriction lifts.
        self.with_record_literal(|p| p.parse_expr(0));
        self.eat_trivia();
        if self.at(SyntaxKind::RParen) {
            self.bump();
        } else {
            self.emit_error_at_cursor("E0049", "expected `)` to close parenthesized expression");
        }
        self.builder.finish_node();
    }

    fn parse_unary_expr(&mut self) {
        // Right-binding power 60 — see the table in 03-parser.md. The
        // `-` token covers numeric negation only; boolean `not` is
        // handled separately under E0047 until precedence lands.
        self.builder.start_node(SyntaxKind::UnaryExpr);
        self.bump(); // consume `-`
        self.parse_expr(60);
        self.builder.finish_node();
    }

    /// Apply postfix operators (`.` member access, `(` call, `{` record
    /// literal, `[` index) for as long as the current token is one. The
    /// checkpoint marks where the receiver started; each postfix wraps
    /// everything from the checkpoint to the current end in the postfix
    /// node.
    ///
    /// Slice 19 adds `{` as a conditional postfix: the lookahead in
    /// [`Parser::at_record_expr_start`] (see `record_expr.rs`)
    /// disambiguates a record literal (`Point { x: 1 }`) from the body
    /// brace of an enclosing block-bodied production (`match e { ... }`,
    /// `for x in xs { ... }`). A negative lookahead leaves the `{` in
    /// place and breaks the postfix loop so the outer production claims
    /// the brace for its body slot.
    ///
    /// Slice 20 adds `[` as an unconditional postfix: at this point in
    /// the Pratt loop a primary has already been parsed, so `[` cannot
    /// be the leading bracket of a [`SyntaxKind::ListExpr`] (that branch
    /// is reached only via `parse_primary`). The grammar is
    /// `Receiver [ Expr ]` — exactly one index expression, no
    /// comma-separated multi-index form. Chained access (`xs[0][1]`) is
    /// built by the loop folding successive `[` postfixes over the
    /// receiver, mirroring how `.` chains build `a.b.c`.
    fn parse_postfix_loop(&mut self, cp: Checkpoint) {
        loop {
            match self.current() {
                SyntaxKind::Dot => {
                    self.builder.start_node_at(cp, SyntaxKind::MemberExpr);
                    self.bump(); // consume `.`
                    self.expect(SyntaxKind::Ident, "E0051", "expected identifier after `.`");
                    self.builder.finish_node();
                }
                SyntaxKind::LParen => {
                    self.builder.start_node_at(cp, SyntaxKind::CallExpr);
                    self.parse_arg_list();
                    self.builder.finish_node();
                }
                SyntaxKind::LBrace if !self.no_record_literal && self.at_record_expr_start() => {
                    self.parse_record_expr(cp);
                }
                SyntaxKind::LBracket => {
                    self.parse_index_expr(cp);
                }
                _ => break,
            }
        }
    }

    /// Slice-20 indexing: `Receiver [ Expr ]`. The leading `[` is
    /// consumed unconditionally so the surrounding Pratt loop always
    /// sees forward motion even when the index slot is malformed; the
    /// inner `parse_expr(0)` emits the existing E0048 if the expression
    /// is missing (e.g. `xs[]`), so no slot-specific "missing index"
    /// code is needed — the convention mirrors `parse_arg_list`'s use
    /// of E0048 for a missing argument expression.
    fn parse_index_expr(&mut self, cp: Checkpoint) {
        self.builder.start_node_at(cp, SyntaxKind::IndexExpr);
        self.bump(); // consume `[`
        self.eat_trivia();
        // Inside the index brackets the record-literal restriction lifts.
        self.with_record_literal(|p| p.parse_expr(0));
        self.eat_trivia();
        if self.at(SyntaxKind::RBracket) {
            self.bump();
        } else {
            self.emit_error_at_cursor("E0079", "expected `]` to close index expression");
        }
        self.builder.finish_node();
    }

    fn parse_arg_list(&mut self) {
        self.builder.start_node(SyntaxKind::ArgList);
        self.bump(); // consume `(`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RParen) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0050", "expected `)` to close argument list");
                break;
            }
            // Inside the parenthesized argument list a `{` after a path is
            // unambiguously a record literal, so clear any control-flow-head
            // record-literal restriction for the argument expression.
            self.with_record_literal(|p| p.parse_expr(0));
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::RParen) {
                self.emit_error_at_cursor("E0050", "expected `)` to close argument list");
                break;
            }
        }
        self.builder.finish_node();
    }

    /// Slice-18 list literal: `[ ( Expr (, Expr)* ,? )? ] Turbofish?`. The
    /// element / trailing-comma / close-bracket loop mirrors
    /// `parse_list_pattern` in `pattern.rs` — same brackets, same
    /// trailing-comma rule, same eat-comma-then-peek convention — but
    /// each element is a full expression and there is no rest sigil
    /// (`[..xs]` is pattern-only per
    /// [syntax.md#list-patterns](../../../../docs/syntax.md#list-patterns);
    /// a stray `..` falls through to the inner `parse_expr` which emits
    /// E0048, and the loop's "expected `,` or `]`" recovery then handles
    /// the unconsumed `..`).
    ///
    /// The literals slice attaches the optional value-position
    /// [`SyntaxKind::Turbofish`] after the closing `]`: `[1, 2, 3]::<Int, 12>`
    /// pins the element type and the size bound, and `[]::<Int, 12>` is the
    /// only well-formed empty literal (a bare `[]` cannot synthesize its
    /// element type or bound — that is the type stage's E0713). Unlike the
    /// `{}::<T>` empty-record turbofish, the list opener is never ambiguous
    /// with a block, so no `at_empty_literal_turbofish` guard is needed — the
    /// turbofish is read inline here, on both the empty and non-empty forms,
    /// via the shared [`Self::parse_turbofish`] production
    /// ([syntax.md#disambiguating--from-comparison](../../../../docs/syntax.md#disambiguating--from-comparison)).
    fn parse_list_expr(&mut self) {
        self.builder.start_node(SyntaxKind::ListExpr);
        self.bump(); // consume `[`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RBracket) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0075", "expected `]` to close list literal");
                break;
            }
            // Inside the list-literal brackets the record-literal restriction
            // lifts.
            self.with_record_literal(|p| p.parse_expr(0));
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::RBracket) {
                self.emit_error_at_cursor("E0075", "expected `]` to close list literal");
                break;
            }
        }
        if self.at_turbofish_start() {
            self.parse_turbofish();
        }
        self.builder.finish_node();
    }
}

/// `(left, right)` binding power for an infix operator, or `None` if
/// the token is not a slice-10 binary operator. Left-associative ops
/// use `(n, n+1)`; the table in 03-parser.md fixes the exact numbers.
///
/// Slice 23 added the range tier `(35, 36)` between add/sub `(40, 41)`
/// and comparison `(30, 31)`: `a + 1 .. b * 2` parses as
/// `(a + 1) .. (b * 2)` (range looser than arithmetic) and
/// `a..b < c..d` parses as `(a..b) < (c..d)` (range tighter than
/// comparison). Same numbers for `..` (exclusive) and `..=` (inclusive)
/// because the inclusivity is a node-level discriminator, not a
/// precedence one. Left-associative for uniformity with the rest of
/// the table; chained-range detection (`a..b..c`) is a semantic
/// concern for the type/flow stage, mirroring how chained-comparison
/// detection is handled.
/// Left/right binding power of the `with` operator (docs/records.md).
/// Looser than every entry in [`infix_binding_power`] so `a + b with c`
/// reads as `(a + b) with c`; left-associative `(10, 11)` chains
/// `x with p with { f: 1 }` as `((x with p) with { f: 1 })`. Kept out of
/// `infix_binding_power` because the right operand has a bespoke shape
/// (record-literal override vs projection source), handled inline in
/// [`Parser::parse_expr`].
const WITH_BP: (u8, u8) = (10, 11);

const fn infix_binding_power(kind: SyntaxKind) -> Option<(u8, u8)> {
    Some(match kind {
        SyntaxKind::Star | SyntaxKind::Slash | SyntaxKind::Percent => (50, 51),
        SyntaxKind::Plus | SyntaxKind::Minus => (40, 41),
        SyntaxKind::DotDot | SyntaxKind::DotDotEq => (35, 36),
        SyntaxKind::LAngle | SyntaxKind::LAngleEq | SyntaxKind::RAngle | SyntaxKind::RAngleEq => {
            (30, 31)
        }
        SyntaxKind::EqEq | SyntaxKind::BangEq => (20, 21),
        _ => return None,
    })
}

/// Node kind to wrap an infix operator's `(LHS, op, RHS)` triple under.
/// Slice 10 lands every binary as [`SyntaxKind::BinaryExpr`]; slice 23
/// carves out `..` / `..=` into [`SyntaxKind::RangeExpr`] so the AST
/// projection's range accessors don't ride on the generic binary shape.
/// The function is total over the keys of [`infix_binding_power`] so the
/// Pratt loop never needs a fallback; callers must check binding power
/// first.
const fn infix_node_kind(kind: SyntaxKind) -> SyntaxKind {
    match kind {
        SyntaxKind::DotDot | SyntaxKind::DotDotEq => SyntaxKind::RangeExpr,
        _ => SyntaxKind::BinaryExpr,
    }
}

/// True iff `kind` is one of the boolean keywords whose precedence is
/// still undecided in `syntax.md`. The parser emits E0047 and bails on
/// sight; `is not` is detected via the leading `Is` token (the lexer
/// keeps them as two separate tokens — see `ck_lex::keyword_lookup`).
const fn is_bool_keyword_op(kind: SyntaxKind) -> bool {
    matches!(kind, SyntaxKind::And | SyntaxKind::Or | SyntaxKind::Is)
}
