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
//! Operators B1: the parser holds NO operator table. Every DECLARED symbol
//! operator — arithmetic, comparison, bitwise, the value-logical `&&`/`||`, and
//! the prefix `-`/`~`/`!` — comes from `Operators.ck` via the [`OperatorTable`]
//! (`operator_table.rs`); its Pratt binding power derives from the declared
//! `precedence` alone ([`op_bp`]), and a same-precedence chain is a parse error
//! (no associativity — universal). What stays parser mechanism here is the
//! WORD/SIGIL grammar that is deliberately NOT operators (absent from
//! `Operators.ck`): the type-algebra words `and`/`or` (infix
//! [`SyntaxKind::BinaryExpr`]), `is`/`is not` (a [`SyntaxKind::TypeTestExpr`]),
//! prefix `not` ([`NOT_BP`]), the `with` mutation form ([`WITH_BP`]), and the
//! `..`/`..=` range sigil ([`SyntaxKind::RangeExpr`]) — each with its own
//! justified binding constant below the operator space.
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
    let mut parser = Parser::new(file, lex_out, crate::standard_operator_table().clone());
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
        while self.fold_one_infix(cp, min_bp) {}
    }

    /// Fold ONE infix step at checkpoint `cp` into the LHS, or report that
    /// nothing binds at `min_bp`. Returns `true` (the Pratt loop continues) if
    /// it folded, `false` (stop) otherwise. Order: the WORD/SIGIL grammar kept
    /// as parser mechanism — `is` type test, `with` mutation, `and`/`or` type-
    /// algebra words, the `..`/`..=` range sigil — then a DECLARED symbol
    /// operator from the `Operators.ck` table (operators B1).
    fn fold_one_infix(&mut self, cp: Checkpoint, min_bp: u8) -> bool {
        let op = self.current();
        // `is` / `is not` — value-position type test (WORD). No right binding
        // power (its right operand is a type); the optional `not` folds in.
        if op == SyntaxKind::Is {
            if TYPE_TEST_BP < min_bp {
                return false;
            }
            self.builder.start_node_at(cp, SyntaxKind::TypeTestExpr);
            self.bump(); // consume `is`
            if self.at(SyntaxKind::Not) {
                self.bump(); // consume the `not` of `is not`
            }
            self.parse_type_expr_single();
            self.builder.finish_node();
            self.parse_postfix_loop(cp);
            return true;
        }
        // `with` / `with mut` — the single mutation form (WORD). Bespoke RHS
        // (record-literal override vs projection), handled in `parse_with_tail`.
        if op == SyntaxKind::With {
            if WITH_BP.0 < min_bp {
                return false;
            }
            self.parse_with_tail(cp);
            self.parse_postfix_loop(cp);
            return true;
        }
        // `and` / `or` type-algebra WORDS and the `..` / `..=` range SIGIL —
        // kept as parser mechanism (NOT operators; absent from `Operators.ck`),
        // left-associative. `and`/`or` fold a generic `BinaryExpr`; range folds
        // a distinct `RangeExpr` (its `lo()`/`hi()`/`inclusive()` accessors).
        let word = match op {
            SyntaxKind::And => Some((AND_BP, SyntaxKind::BinaryExpr)),
            SyntaxKind::Or => Some((OR_BP, SyntaxKind::BinaryExpr)),
            SyntaxKind::DotDot | SyntaxKind::DotDotEq => Some((RANGE_BP, SyntaxKind::RangeExpr)),
            _ => None,
        };
        if let Some(((l_bp, r_bp), node)) = word {
            if l_bp < min_bp {
                return false;
            }
            self.builder.start_node_at(cp, node);
            self.bump();
            self.parse_expr(r_bp);
            self.builder.finish_node();
            self.parse_postfix_loop(cp);
            return true;
        }
        // A DECLARED symbol operator. Binding power derives from the declared
        // `precedence` ALONE ([`op_bp`]) — no operator symbol/precedence/fixity
        // in Rust (operators B1). RHS recurses at `bp + 1` (only a strictly
        // tighter operator binds); no-associativity is enforced after the fold.
        let Some(prec) = self.operators.infix_prec(op) else {
            return false;
        };
        let bp = op_bp(prec);
        if bp < min_bp {
            return false;
        }
        self.builder.start_node_at(cp, SyntaxKind::BinaryExpr);
        self.bump(); // consume operator
        self.parse_expr(bp + 1);
        self.builder.finish_node();
        self.parse_postfix_loop(cp);
        self.reject_same_precedence_chain(prec)
    }

    /// The no-associativity guard (`plan_operators.md` §2, universal). After
    /// folding a declared operator at `prec`, a directly-following operator at
    /// the SAME precedence may not chain — the grouping must be parenthesised
    /// (`a + b + c` → `(a + b) + c`). Emits the parentheses-required error and
    /// stops the fold; otherwise the Pratt loop continues. Returns whether to
    /// continue folding.
    fn reject_same_precedence_chain(&mut self, prec: u8) -> bool {
        if self.operators.infix_prec(self.current()) == Some(prec) {
            self.emit_error_at_cursor(
                "E0146",
                "same-precedence operators do not chain without parentheses \
                 (no associativity is universal); write `(a op b) op c`",
            );
            return false;
        }
        true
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
        // A DECLARED prefix operator (`-`, `~`, `!` from `Operators.ck`) —
        // table-driven, right-binding-power from the declared `precedence`
        // alone (operators B1). `not` is NOT here: it is a type-algebra WORD
        // (kept below as its own arm). No prefix glyph's identity or binding
        // lives in Rust.
        if let Some(prec) = self.operators.prefix_prec(self.current()) {
            self.parse_unary_expr(op_bp(prec));
            return;
        }
        match self.current() {
            SyntaxKind::IntLit
            | SyntaxKind::FloatLit
            | SyntaxKind::StringLit
            | SyntaxKind::CharLit
            | SyntaxKind::PatternLit
            // An exotic literal (`#12121200`) the lexer already recognized as one
            // `TypedLit` token — it parses as an ordinary literal primary; its
            // claimed type is resolved downstream (`plan_literals` §5).
            | SyntaxKind::TypedLit
            | SyntaxKind::TrueKw
            | SyntaxKind::FalseKw => self.parse_literal_primary(),
            // `Trait` heads a value path only as the operator-witness reference
            // `trait.method(…)` inside an `operator` body (operators B1); it is
            // contextually a value there, resolved by B2. Everywhere else a
            // bare `trait` in value position falls through to resolve as an
            // unresolved name, exactly as before.
            // `true`: value position, so a terminal `::Name<Args>` is the
            // coercion turbofish and is left for the postfix loop to fold.
            SyntaxKind::Ident | SyntaxKind::Trait => self.parse_path_expr(true),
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
            // `state` in value position — the actor's state record as a value
            // (owner, 2026-07-22: state is "global" for the actor). One
            // `StateExpr` node wrapping the keyword; `.field` postfix and
            // `with mut` fold over it exactly as over any primary.
            SyntaxKind::State => {
                self.builder.start_node(SyntaxKind::StateExpr);
                self.bump(); // consume `state`
                self.builder.finish_node();
            }
            // NB: `while` is NOT a primary. MA1.1b re-homed it as a
            // block-bodied STATEMENT (`parse_while_stmt`, dispatched by
            // `try_parse_stmt_keyword` beside `for`) — iteration is a
            // statement for BOTH loop forms (`docs/syntax.md` §Loops), so
            // slice-22's expression production is retired.
            // Prefix `not` (type-algebra logical negation, right-bp [`NOT_BP`])
            // — a WORD, kept as parser mechanism (not an operator). Binds
            // looser than `is` and tighter than `and` / `or` per the
            // value-position precedence (docs/syntax.md). The value-logical
            // `!` and numeric `-` are declared prefix operators, handled above.
            SyntaxKind::Not => self.parse_unary_expr(NOT_BP),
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

    /// A scalar / boolean / char **literal** primary, wrapped in a
    /// [`SyntaxKind::Literal`] node. On a **numeric** or **string** literal the
    /// optional turbofish carries one of the two §1b surfaces, told apart by the
    /// first character after `::`: a `<` opens the SPECIALIZATION turbofish
    /// (`8::<i32>` — kept for the type stage to reject as ill-formed on a
    /// non-generic literal, E0747), a letter opens the COERCION target (`8::i32`,
    /// `"hi"::String` — the §1.4 fit-coercion crossing a strict `fn` boundary).
    /// `true` / `'c'` carry no turbofish; a stray `::<` falls through to postfix
    /// recovery.
    fn parse_literal_primary(&mut self) {
        let tok_kind = self.current();
        self.builder.start_node(SyntaxKind::Literal);
        self.bump();
        if matches!(
            tok_kind,
            SyntaxKind::IntLit | SyntaxKind::FloatLit | SyntaxKind::StringLit
        ) {
            if self.at_turbofish_start() {
                self.parse_turbofish();
            } else if self.at_coercion_target_start() {
                self.parse_coercion_target();
            }
        }
        self.builder.finish_node();
    }

    /// Non-consuming peek: is the upcoming `{` an **empty-literal
    /// turbofish** (`{}::<T>`) rather than a block? The universal turbofish
    /// pins an empty record / map literal's type (inference.md · turbofish;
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

    /// Prefix unary: a DECLARED prefix operator (`-`/`~`/`!`, `right_bp` from
    /// the table via [`op_bp`]) or the type-algebra WORD `not` (`right_bp` =
    /// [`NOT_BP`]). The caller has verified the leading token; the
    /// right-binding-power fixes how much the operand greedily captures —
    /// `not x is Int` reads as `not (x is Int)` because [`NOT_BP`] is below the
    /// type-test tier ([`TYPE_TEST_BP`]) but above `and` / `or`.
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
                // The postfix `::Type` COERCION (§1b): the letter-led
                // `<value>::Type` surface folds onto any completed postfix
                // receiver — `(a + b)::usize`, `f()::T`, `a.b::T`, `xs[i]::T`.
                // Guarded by [`Self::at_coercion_target_start`] (`::` then a
                // letter), so the `::<…>` SPECIALIZATION turbofish (`::` then
                // `<`) is NOT claimed here — it breaks the loop, a distinct
                // surface. A bare-path receiver reaches this arm in exactly one
                // shape: the ARGUMENT-carrying coercion target `a::String<128>`,
                // which `parse_path_expr` declines as a segment (a segment has
                // nowhere to put type arguments) and leaves whole for the fold
                // — `Grammar.ckx` · `coercion_tail`. Every argument-free `::`
                // is still consumed by the path parser, so the §1b
                // value-vs-access split needs no parser decision here.
                SyntaxKind::Colon2 if self.at_coercion_target_start() => {
                    self.builder.start_node_at(cp, SyntaxKind::CoercionExpr);
                    self.parse_coercion_target();
                    self.builder.finish_node();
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
    /// (`[..xs]` is pattern-only per syntax.md · "List patterns";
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
    /// (syntax.md · "Disambiguating `::` from comparison").
    ///
    /// The element count is BOUNDED at [`LIST_LIT_MAX_ITEMS`] — the `max 128`
    /// `Grammar.ckx` declares on `list_lit` — and the 129th element is
    /// **E0148**. A literal's elements are all visible to the parser, so
    /// counting them is the whole enforcement; nothing downstream has to
    /// re-derive the bound.
    fn parse_list_expr(&mut self) {
        self.builder.start_node(SyntaxKind::ListExpr);
        self.bump(); // consume `[`
        let mut items: usize = 0;
        let mut over_cap_reported = false;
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
            if items == LIST_LIT_MAX_ITEMS && !over_cap_reported {
                // ONE diagnostic per literal, at the first element past the
                // cap, and then keep parsing: the remaining elements are
                // well-formed expressions and a second pass over them would
                // report the same single fact N times.
                over_cap_reported = true;
                self.emit_error_at_cursor(
                    "E0148",
                    format!(
                        "list literal has more than {LIST_LIT_MAX_ITEMS} elements — \
                         the declared maximum"
                    ),
                );
            }
            // Inside the list-literal brackets the record-literal restriction
            // lifts.
            self.with_record_literal(|p| p.parse_expr(0));
            items += 1;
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
        } else if self.at_coercion_target_start() {
            // `[]::List<Int, 2>` / `[1, 2, 3]::List<Int, 12>` — the letter-led
            // COERCION surface (§1b): the empty former coerces into a bound-`N`
            // list, and a populated former re-bounds (fit-gated one-way). The
            // `::<Elem, Bound>` SPECIALIZATION form above (`[]::<Int>`) is
            // untouched.
            self.parse_coercion_target();
        }
        self.builder.finish_node();
    }
}

/// Maximum number of elements in one list literal — the `max 128` declared on
/// `Grammar.ckx`'s `list_lit` production, enforced here (over it → **E0148**).
///
/// This is a **language limit, not a ratchet**: the seeding row in
/// `ck_driver/tests/grammar_stage1.rs` (`max_bound_seeds`, `("list_lit",
/// "items", …)`) carries the reason for the number, and G-P in
/// `ck_driver/tests/grammar_structure.rs`
/// (`the_parser_enforces_the_declared_list_literal_bound`) reconciles this
/// constant against the grammar's own text on every run, so declared and
/// enforced cannot drift apart (Law 4: declared == actual, both directions).
pub const LIST_LIT_MAX_ITEMS: usize = 128;

// -- Binding-power space (operators B1) ------------------------------------
//
// The DECLARED symbol operators (`Operators.ck`) get their Pratt binding power
// from [`op_bp`] — a uniform transform of the table-supplied `precedence`, with
// NO per-symbol number and NO fixity/precedence content in Rust (that lived in
// the killed `infix_binding_power` / `infix_node_kind`). Everything below is
// the WORD/SIGIL grammar that is deliberately NOT operators (absent from
// `Operators.ck`): the type-algebra logical words (`and`/`or`/`is`/`not`), the
// single mutation form (`with`), and the range/spread sigil (`..`/`..=`). These
// keep their own associativity and their own binding constants — kept as parser
// mechanism per the operators-B1 boundary ruling (TYPE logical = words, VALUE
// logical = the declared `&&`/`||` symbols; owner 2026-07-09).

/// Pratt binding power of a declared operator, derived from its `precedence`
/// ALONE. `OP_SCALE` spaces adjacent precedences so the loose word tiers below
/// interleave (range sits between the comparison and additive operator tiers);
/// `OP_BASE` lifts every operator above the loosest words (`or`/`and`/`is`/
/// `with`), which must bind looser than any symbol operator. A pure uniform
/// transform of the table value — NOT operator content.
const OP_SCALE: u8 = 3;
const OP_BASE: u8 = 12;
pub(crate) const fn op_bp(precedence: u8) -> u8 {
    precedence * OP_SCALE + OP_BASE
}

/// Left/right binding power of `or` — the loosest type-algebra WORD (value
/// position). Left-associative; looser than `and`.
const OR_BP: (u8, u8) = (2, 3);
/// Left/right binding power of `and` — type-algebra WORD, left-associative;
/// tighter than `or`, looser than every symbol operator.
const AND_BP: (u8, u8) = (5, 6);
/// Right-binding-power of prefix `not` (type-algebra WORD) — below the `is`
/// tier ([`TYPE_TEST_BP`]) so `not x is Int` reads as `not (x is Int)`, above
/// `and`/`or` so `not x and y` reads as `(not x) and y`.
const NOT_BP: u8 = 7;
/// Left-binding-power of the `is` / `is not` type test (WORD). Looser than
/// every symbol operator and than `with`; no right-binding-power (its right
/// operand is a type, not a value — no Pratt recursion).
const TYPE_TEST_BP: u8 = 8;
/// Left/right binding power of the `with` mutation form (WORD). Looser than
/// every symbol operator so `a + b with c` reads as `(a + b) with c`;
/// left-associative to chain `x with p with { f: 1 }`. Kept inline (the RHS has
/// a bespoke record-literal/projection shape).
const WITH_BP: (u8, u8) = (10, 11);
/// Left/right binding power of the range / spread SIGIL (`..` / `..=`). Looser
/// than arithmetic and tighter than comparison — `a + 1 .. b * 2` is
/// `(a + 1) .. (b * 2)`, `a..b < c..d` is `(a..b) < (c..d)` — so it sits
/// between the additive and comparison operator tiers. Left-associative;
/// inclusivity is a node-kind discriminator, not a precedence one.
const RANGE_BP: (u8, u8) = (37, 38);
