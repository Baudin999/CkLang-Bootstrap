//! Slice-10 productions: the Pratt expression core; slice 11 wires it
//! into `parse_block` and adds `Block` as a primary. Slice 18 adds the
//! list-literal branch (`[a, b, c]`, `[]`) as a primary; slice 19 adds
//! the record-literal branch (`R { x: 1, y: 2 }`) as a conditional
//! postfix; slice 20 adds the indexing branch (`Receiver [ Expr ]`) as a
//! postfix alongside `.` and `(...)`; slice 21 adds the `if Expr Block`
//! / `else (IfExpr | Block)` branch as a primary (production lives in
//! `if_expr.rs`); slice 22 adds the `while Expr Block` branch as a
//! primary (production lives in `while_stmt.rs`); slice 23 adds the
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
//! The type-algebra operators (`and`, `or`, `not`, `is`, `is not`) occupy
//! the loosest tier of the table (looser than `with`), locked 2026-06-03 in
//! `docs/impl/03-parser.md#boolean-keyword-algebra-value-position-precedence-locked-2026-06-03`:
//! `is` / `is not` fold a [`SyntaxKind::TypeTestExpr`] (left = 8; the right
//! operand is a single type, not a value expression); `and` / `or` are
//! ordinary infix [`SyntaxKind::BinaryExpr`]s at `(6, 7)` / `(4, 5)`; `not`
//! is a prefix [`SyntaxKind::UnaryExpr`] at right-binding-power 7. The
//! value-logical `&&` / `||` (B6a, SYMBOLS — distinct from the type-algebra
//! `and` / `or` WORDS) are infix [`SyntaxKind::BinaryExpr`]s at `(16, 17)` /
//! `(14, 15)` (looser than comparison, `&&` tighter than `||`), and `!` is a
//! prefix [`SyntaxKind::UnaryExpr`] at right-binding-power [`BANG_BP`].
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
            // `is` / `is not` — a value-position type test (docs/syntax.md ·
            // value-position precedence). Left-binding-power 8 (looser than
            // every value operator incl. `with`); the right operand is a
            // single type, parsed by `parse_type_expr_single`, so a trailing
            // `or` stays the value-level logical connective rather than a
            // union continuation. The optional `not` after `is` folds into
            // the same `TypeTestExpr`.
            if op == SyntaxKind::Is {
                if TYPE_TEST_BP < min_bp {
                    break;
                }
                self.builder.start_node_at(cp, SyntaxKind::TypeTestExpr);
                self.bump(); // consume `is`
                if self.at(SyntaxKind::Not) {
                    self.bump(); // consume the `not` of `is not`
                }
                self.parse_type_expr_single();
                self.builder.finish_node();
                self.parse_postfix_loop(cp);
                continue;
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
                self.parse_with_tail(cp);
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

    /// Parse the tail of a `with` / `with mut` expression, wrapping the
    /// already-parsed target at checkpoint `cp`. One-token lookahead for the
    /// `mut` keyword chooses the node kind (`MA3c-2a`;
    /// docs/syntax.md#mutation-with-and-with-mut) — the copy/mutate split is
    /// a node-kind discriminator, never a second precedence tier, and both
    /// forms share the RHS grammar: a `{ field: value }` record brace
    /// (override / patch form) or any expression at `with`'s right binding
    /// power (projection source / whole-value replacement).
    fn parse_with_tail(&mut self, cp: Checkpoint) {
        let mutate = self.nth(1) == SyntaxKind::Mut;
        let kind = if mutate {
            SyntaxKind::WithMutExpr
        } else {
            SyntaxKind::WithExpr
        };
        self.builder.start_node_at(cp, kind);
        self.bump(); // consume `with`
        if mutate {
            self.bump(); // consume `mut`
        }
        if self.at(SyntaxKind::LBrace) && self.at_record_expr_start() {
            let rhs = self.builder.checkpoint();
            self.parse_record_expr(rhs);
        } else {
            self.parse_expr(WITH_BP.1);
        }
        self.builder.finish_node();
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
                // **Literal turbofish** (TY3) — the coercion surface `e::<T>`
                // (universal explicit-pin, inference.md): a **numeric** literal
                // (`8::<i32>`) coerces to a scalar target, and a **string**
                // literal (`"hi"::<String<64>>` / `"hi"::<String>`) to a bounded
                // `String<N>` (values V4 — the §1.4 fit-coercion crossing a
                // strict `fn` boundary). `true::<…>` / `'c'::<…>` stay nonsense,
                // rejected here; a stray `::<` falls through to postfix recovery.
                if matches!(
                    tok_kind,
                    SyntaxKind::IntLit | SyntaxKind::FloatLit | SyntaxKind::StringLit
                ) && self.at_turbofish_start()
                {
                    self.parse_turbofish();
                }
                self.builder.finish_node();
            }
            SyntaxKind::Ident => self.parse_path_or_spawn(),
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
            // The structural `Tuple` literal `(| e1, e2 |)` / `(| a: e1, b: e2 |)`.
            // A distinct head token (`(|`), so it never collides with the
            // `LParen` lambda/paren disambiguation above.
            SyntaxKind::LParenPipe => self.parse_tuple_expr(),
            SyntaxKind::LBrace if self.at_empty_literal_turbofish() => {
                self.parse_empty_literal_turbofish();
            }
            SyntaxKind::LBrace => self.parse_block(),
            SyntaxKind::LBracket => self.parse_list_expr(),
            SyntaxKind::Match => self.parse_match_expr(),
            SyntaxKind::If => self.parse_if_expr(),
            // NB: `while` is NOT a primary. MA1.1b re-homed it as a
            // block-bodied STATEMENT (`parse_while_stmt`, dispatched by
            // `try_parse_stmt_keyword` beside `for`) — iteration is a
            // statement for BOTH loop forms (`docs/syntax.md` §Loops), so
            // slice-22's expression production is retired.
            // Prefix `-` (numeric negation, right-bp 60) and prefix `not`
            // (type-algebra logical negation, right-bp 7). Both wrap a
            // `UnaryExpr`; the right-binding-power differs so `not` binds
            // looser than `is` and tighter than `and` / `or` per the
            // value-position precedence (docs/syntax.md).
            SyntaxKind::Minus => self.parse_unary_expr(NEG_BP),
            SyntaxKind::Not => self.parse_unary_expr(NOT_BP),
            // Prefix `!` (value-logical negation, B6a) — a SYMBOL distinct from
            // the type-algebra `not` keyword. Right-bp [`BANG_BP`] binds tighter
            // than comparisons so `!a == b` reads as `(!a) == b`.
            SyntaxKind::Bang => self.parse_unary_expr(BANG_BP),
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
            // `:: spawn` is the actor spawn expression, not a path segment
            // (`spawn` is a reserved keyword, never an `Ident`). Stop here and
            // leave the `:: spawn` for `parse_spawn_tail` (dispatched by the
            // `parse_primary` caller) to wrap the parsed target in a
            // `SpawnExpr`.
            if self.nth(1) == SyntaxKind::Spawn {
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

    /// Parse an `Ident`-headed primary: a value-position path, or — when a
    /// `:: spawn` follows the path — the actor spawn expression
    /// `<TypePath>::spawn(args)`. The path parser stops before a `:: spawn` (it
    /// cannot consume the reserved `spawn` keyword as a path segment); this
    /// wrapper then folds the parsed target path + arg list into a `SpawnExpr`.
    /// Any other path stays a bare `PathExpr`. `spawn` stays reserved: this is
    /// the only value-position site it is legal (beside the actor `spawn` SLOT).
    fn parse_path_or_spawn(&mut self) {
        let cp = self.builder.checkpoint();
        self.parse_path_expr();
        if self.at(SyntaxKind::Colon2) && self.nth(1) == SyntaxKind::Spawn {
            self.parse_spawn_tail(cp);
        }
    }

    /// Wrap an already-parsed target path (at checkpoint `cp`) and the
    /// trailing `:: spawn (args)` in a [`SyntaxKind::SpawnExpr`] — the actor
    /// spawn expression `<TypePath>::spawn(args)`. The caller
    /// ([`Self::parse_primary`]) has verified the cursor sits on `:: spawn`
    /// after the target path. The `Spawn` token kind is the signal — `spawn`
    /// stays a reserved keyword with no contextual re-interpretation. A
    /// missing `(` after `spawn` is **E0126** (the arg list is mandatory: a
    /// spawn is always a call).
    fn parse_spawn_tail(&mut self, cp: Checkpoint) {
        self.builder.start_node_at(cp, SyntaxKind::SpawnExpr);
        self.bump(); // consume `::`
        self.bump(); // consume the `spawn` keyword
        if self.at(SyntaxKind::LParen) {
            self.parse_arg_list();
        } else {
            self.emit_error_at_cursor("E0126", "expected `(` after `spawn`");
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

    /// Prefix unary: `-` (numeric, `right_bp` = [`NEG_BP`]) or `not`
    /// (type-algebra logical, `right_bp` = [`NOT_BP`]). The caller has
    /// verified the leading token; the right-binding-power fixes how much
    /// the operand greedily captures — `not x is Int` reads as
    /// `not (x is Int)` because [`NOT_BP`] (7) is below the type-test tier
    /// (8) but above `and` / `or`.
    fn parse_unary_expr(&mut self, right_bp: u8) {
        self.builder.start_node(SyntaxKind::UnaryExpr);
        self.bump(); // consume `-` or `not`
        self.parse_expr(right_bp);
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
                    // The selector is a field/label `Ident` (`r.field`, `t.name`)
                    // or an `IntLit` positional tuple index (`t.0`). Both are one
                    // token; the CST accessor and resolver read which by kind.
                    if self.at(SyntaxKind::IntLit) {
                        self.bump();
                    } else {
                        // Selector name slot: an ordinary identifier, or a
                        // contextual-name keyword (`not`) accepted as an
                        // identifier here (owner 2026-07-18) — so `a.not()`
                        // reads `not` as the method selector, not the prefix
                        // operator (which is still the keyword everywhere else).
                        self.expect_name("E0051", "expected a field name or tuple index after `.`");
                    }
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

    /// The structural `Tuple` literal `(| e1, e2 |)` / `(| a: e1, b: e2 |)`.
    /// Caller asserts the cursor is at `(|`. Each component is an optional
    /// `Ident :` label ([`Self::parse_tuple_component_label`]) followed by a
    /// full expression; a trailing comma is allowed. Inside the delimiter the
    /// record-literal restriction lifts (as in `parse_arg_list`). A missing
    /// `|)` is **E0131**.
    fn parse_tuple_expr(&mut self) {
        self.builder.start_node(SyntaxKind::TupleExpr);
        self.bump(); // consume `(|`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::PipeRParen) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0131", "expected `|)` to close tuple literal");
                break;
            }
            self.parse_tuple_component_label();
            self.with_record_literal(|p| p.parse_expr(0));
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::PipeRParen) {
                self.emit_error_at_cursor("E0131", "expected `|)` to close tuple literal");
                break;
            }
        }
        self.builder.finish_node();
    }

    pub(super) fn parse_arg_list(&mut self) {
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
        // Value-logical short-circuit connectives (B6a, SYMBOLS): looser than
        // every comparison so `a == b && c == d` reads as `(a == b) && (c == d)`,
        // and `&&` tighter than `||`. Both left-associative. DISTINCT from the
        // type-algebra `and` / `or` (WORDS, below) — the three-layer taxonomy
        // (owner 2026-07-09).
        SyntaxKind::AmpAmp => (16, 17),
        SyntaxKind::PipePipe => (14, 15),
        // Type-algebra logical connectives (value position), looser than
        // `with` (10, 11): `and` tighter than `or`, both left-associative.
        // Locked 2026-06-03 (docs/impl/03-parser.md).
        SyntaxKind::And => (6, 7),
        SyntaxKind::Or => (4, 5),
        _ => return None,
    })
}

/// Right-binding-power of prefix `-` (numeric negation).
const NEG_BP: u8 = 60;
/// Right-binding-power of prefix `!` (value-logical negation, B6a). Binds as
/// tightly as `-` so `!a == b` reads as `(!a) == b` and `!a && b` as
/// `(!a) && b` — `!` tighter than every comparison / logical infix.
const BANG_BP: u8 = 60;
/// Right-binding-power of prefix `not` (type-algebra logical negation) —
/// below the `is` type-test tier ([`TYPE_TEST_BP`] = 8) so `not x is Int`
/// reads as `not (x is Int)`, and above `and` / `or` so `not x and y`
/// reads as `(not x) and y`.
const NOT_BP: u8 = 7;
/// Left-binding-power of the `is` / `is not` type test. Looser than every
/// value operator (`with` is `(10, 11)`) so the test's left operand is the
/// whole preceding value expression; the test takes no right-binding-power
/// because its right operand is a type, not a value (no Pratt recursion).
const TYPE_TEST_BP: u8 = 8;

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
