//! Slice-19 production: record-literal expressions (`R { x: 1, y: 2 }`).
//!
//! Grammar (locked in `docs/impl/03-parser.md#slice-19-record-literals`):
//!
//! ```text
//! RecordExpr          ::= PathExpr { RecordExprFieldList }   -- postfix after path
//! RecordExprFieldList ::= RecordExprField (, RecordExprField)* ,?
//! RecordExprField     ::= Ident : Expr
//! ```
//!
//! Pun-shorthand (`Point { x }`, `Point { x, y }`) is intentionally
//! **not** in the grammar. The slice-19 design (locked 2026-05-22) makes
//! the `:` the discriminator: every field is `Ident : Expr`. The reason
//! is the `{`-collision with block-bodied control flow (slice 14
//! `match Scrutinee { ... }`, slice 16 `for x in Iterable { ... }`,
//! future `while`/`if`). A naive `Path {` postfix would slurp the body
//! brace of any of those constructs into a `RecordExpr`. Requiring
//! `Ident :` to enter the production keeps the language LL-style
//! predictive with bounded lookahead — and matches the cklang principle
//! that every operator has exactly one job (`{` opens a Block; a record
//! literal needs an additional, syntactically visible signal).
//!
//! ## Disambiguation: `Path { ... }` opens what?
//!
//! After a [`SyntaxKind::PathExpr`] in the postfix slot, a `{` can mean
//! two things:
//!
//! - **A record literal** — `Point { x: 1, y: 2 }`, `Config { host:
//!   "ex.com" }`.
//! - **A block in the surrounding production's body slot** — the body of
//!   `match scrutinee { ... }`, `for x in iterable { ... }`, etc. — and
//!   the path expression is just the scrutinee or iterable.
//!
//! The decision is a single-shot, non-consuming, balanced-`(){}[]` scan
//! from the `{` to its matching `}`, checking the first depth-0 field:
//!
//! 1. The first two non-trivia tokens past `{` must be `Ident` then
//!    `:` (any trivia in between is allowed). Otherwise → not a record.
//! 2. Past the `:`, scan with paren/brace/bracket balance for the first
//!    depth-0 token of `,`, `}`, or `->`:
//!    - `,` or `}` first → **record literal**.
//!    - `->` first → **not a record** (it's a match-arm separator at
//!      the enclosing brace).
//!    - EOF or unbalanced close first → **not a record** (let outer
//!      recovery handle the brace).
//!
//! This stretches the parser's "two-token lookahead" budget — the scan
//! is O(token-length-of-the-field-value) — but does **not** introduce
//! backtracking: nothing is consumed, no node is opened, no diagnostic
//! is emitted during the peek. The same shape powers slice-17's
//! lambda-vs-paren disambiguator in `lambda.rs`.
//!
//! Why the `->` carve-out: slice 15 (`docs/impl/03-parser.md#slice-15-catch--defer--return--assert`)
//! documents `e: Err<T>` as the canonical match-arm pattern shape — a
//! [`SyntaxKind::TypeAssertPattern`] formed by slice 13's greedy `:
//! TypeExpr` suffix. The first arm of a `match` body therefore reads
//! `Ident : TypeExpr -> Expr`; without the `->` carve-out the
//! lookahead would classify `match e { x: T -> ... }` as a record
//! literal on `e`, eating the match body. Other constructs (`for`,
//! future `while`/`if`) don't carry an `Ident : ...` shape at depth 0
//! anyway, so the same carve-out covers them by absence.
//!
//! ## Pun-shorthand fallout
//!
//! `Point { x }` and `Point { x, y }` are not record literals at the
//! grammar level. They parse as a [`SyntaxKind::PathExpr`] followed by a
//! brace — which, in expression position, falls through to the outer
//! block-loop and almost certainly emits a slice-11 / slice-12 recovery
//! diagnostic on the trailing `{`. Pattern-side shorthand (`Point { x }`
//! as a [`SyntaxKind::ConsPattern`]) is unaffected — slice 13's
//! [`Parser::parse_field_pattern_list`] runs in pattern position where
//! the `{` is unambiguous.
//!
//! ## Recovery
//!
//! - **Missing `}` at EOF** — E0076 at the cursor; the `RecordExpr`
//!   closes without the brace, the surrounding block's brace-balance
//!   scan picks up the cleanup. Mirrors slice-13's `parse_field_pattern_list`
//!   E0059 at the same slot, with a distinct code because the slot's
//!   grammatical role is distinct (record-literal field list vs
//!   destructuring field-pattern list).
//! - **Field without `:`** — E0077 at the cursor (where `:` was
//!   expected). The field's value still parses via
//!   [`Parser::parse_expr`] so downstream stages see a well-shaped
//!   field; recovery does not skip the value because that would erase
//!   the user's intent.
//! - **Stray token between fields** — E0078 at the offending position,
//!   the token is wrapped in an [`SyntaxKind::Error`] node, the loop
//!   continues so multi-error recovery works.
//! - **Malformed field-value expression** — owned by
//!   [`Parser::parse_expr`]'s existing E0048; no slot-specific code,
//!   mirroring how slice-15 `defer`/`assert` delegate missing-RHS
//!   diagnostics to the expression parser.
//!
//! Cursor progress is guaranteed: [`Parser::parse_record_expr`] consumes
//! the leading `{` unconditionally before any slot-specific recovery,
//! so the surrounding Pratt loop always sees forward motion even on a
//! malformed record literal.
//!
//! The disambiguator helper ([`Parser::at_record_expr_start`]) is
//! intentionally local to this module — it is the only production that
//! needs balanced-brace lookahead with the `:` / `->` split, and
//! exposing it crate-wide would invite later slices to lean on it
//! instead of staying within the predictive-LL(1) discipline.
//!
//! Productions live in their own file so `expr.rs` stays focused on the
//! Pratt core and `lib.rs` stays under the architectural per-file line
//! cap (R3).
//!
//! Diagnostic codes introduced by slice 19 (continuing the lexer-shared
//! `E000X` registry — see the table in the crate root docstring and
//! `docs/impl/03-parser.md`):
//!
//! - **E0076** — expected `}` to close record literal.
//! - **E0077** — expected `:` in record field (pun shorthand not
//!   supported in v0; locked 2026-05-22).
//! - **E0078** — expected field name (identifier) or `}` in record
//!   literal.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;
use ck_syntax::Checkpoint;

use crate::Parser;
use crate::is_trivia;

impl Parser {
    /// Non-consuming peek: does the upcoming `{` open a record-literal
    /// field list rather than a block in the surrounding production's
    /// body slot? See the module docstring for the discriminator rule.
    /// The caller asserts `self.current() == LBrace`. The cursor is
    /// left untouched — the function does not consume or emit anything.
    pub(super) fn at_record_expr_start(&self) -> bool {
        // Anchor the scan at the leading `{`. `current()` peeks past
        // trivia, so the cursor may sit on whitespace — walk forward
        // until the first `{` so the scan starts from the brace, not
        // from trivia.
        let mut idx = self.cursor;
        while let Some(tok) = self.tokens.get(idx) {
            if !is_trivia(tok.kind) {
                break;
            }
            idx += 1;
        }
        let Some(open) = self.tokens.get(idx) else {
            return false;
        };
        debug_assert_eq!(open.kind, SyntaxKind::LBrace);
        idx += 1;

        // Rule (0): an **empty** record literal — `R { }` — has no first
        // field to inspect; the first non-trivia past `{` is the closing
        // `}`. This is the `Panic::raise(SomeError { }, hint)` shape. The
        // caller suppresses record literals (`no_record_literal`) in every
        // position where `{ }` could instead be a control-flow body brace,
        // so reaching here means the empty braces are unambiguously a record.
        idx = skip_trivia(&self.tokens, idx);
        if self.tokens.get(idx).map(|t| t.kind) == Some(SyntaxKind::RBrace) {
            return true;
        }

        // Rule (1): first non-trivia after `{` must be `Ident`.
        let Some(first) = self.tokens.get(idx) else {
            return false;
        };
        if first.kind != SyntaxKind::Ident {
            return false;
        }
        idx += 1;

        // Rule (1, cont.): second non-trivia must be `:`.
        idx = skip_trivia(&self.tokens, idx);
        let Some(colon) = self.tokens.get(idx) else {
            return false;
        };
        if colon.kind != SyntaxKind::Colon {
            return false;
        }
        idx += 1;

        // Rule (2): past the `:`, balanced scan for `,` / `}` / `->`
        // at depth 0. `,` or `}` first → record; `->` first → not a
        // record; EOF or unbalanced close first → not a record.
        scan_field_value_disposition(&self.tokens, idx)
    }

    /// Parse a record-literal field list, wrapping the receiver
    /// expression (the path) in a [`SyntaxKind::RecordExpr`] node via
    /// the postfix checkpoint. Caller asserts the cursor is on the
    /// leading `{` and that [`Self::at_record_expr_start`] has already
    /// confirmed the brace opens a record literal.
    pub(super) fn parse_record_expr(&mut self, cp: Checkpoint) {
        self.builder.start_node_at(cp, SyntaxKind::RecordExpr);
        self.parse_record_expr_field_list();
        self.builder.finish_node();
    }

    fn parse_record_expr_field_list(&mut self) {
        self.builder.start_node(SyntaxKind::RecordExprFieldList);
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0076", "expected `}` to close record literal");
                break;
            }
            if self.at(SyntaxKind::Ident) {
                self.parse_record_expr_field();
            } else {
                // Stray non-Ident token in a field-name slot. Mirror the
                // record-body / field-pattern-list recovery: emit one
                // diagnostic at the offending token, wrap it in an Error
                // node, keep scanning so multi-error recovery works and
                // the loop is guaranteed to make progress.
                let span = self.cursor_span();
                self.diagnostics.push(Diagnostic::error(
                    "E0078",
                    "expected field name (identifier) or `}` in record literal",
                    span,
                ));
                self.builder.start_node(SyntaxKind::Error);
                self.bump();
                self.builder.finish_node();
                continue;
            }
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::RBrace) {
                self.emit_error_at_cursor("E0076", "expected `}` to close record literal");
                break;
            }
        }
        self.builder.finish_node();
    }

    fn parse_record_expr_field(&mut self) {
        self.builder.start_node(SyntaxKind::RecordExprField);
        self.bump(); // consume the field-name Ident (validated by caller)
        // The `:` is mandatory — pun-shorthand is not in the grammar
        // per the slice-19 discriminator. A missing `:` emits E0077; the
        // parser still attempts to parse the value via `parse_expr` so
        // downstream stages see a well-shaped field (with an Error in
        // place of the colon).
        self.expect(
            SyntaxKind::Colon,
            "E0077",
            "expected `:` in record field (pun shorthand not supported in v0)",
        );
        self.parse_expr(0);
        self.builder.finish_node();
    }
}

/// Walk forward over trivia tokens, returning the index of the first
/// non-trivia token at or after `idx`. Returns the input vector's
/// length when no non-trivia token exists past `idx`.
fn skip_trivia(tokens: &[ck_lex::Token], mut idx: usize) -> usize {
    while let Some(tok) = tokens.get(idx) {
        if !is_trivia(tok.kind) {
            return idx;
        }
        idx += 1;
    }
    idx
}

/// Past the field's leading `Ident :`, decide whether the field's
/// value closes on `,` / `}` (record literal) or runs into an `->`
/// (match-arm separator at the enclosing brace, not a record). Returns
/// `true` for record-literal disposition. EOF or unbalanced close
/// returns `false` so the outer parser keeps the `{` for its body slot.
fn scan_field_value_disposition(tokens: &[ck_lex::Token], mut idx: usize) -> bool {
    let mut paren_depth: u32 = 0;
    let mut brace_depth: u32 = 0;
    let mut bracket_depth: u32 = 0;
    while let Some(tok) = tokens.get(idx) {
        match tok.kind {
            SyntaxKind::LParen => paren_depth = paren_depth.saturating_add(1),
            SyntaxKind::RParen => paren_depth = paren_depth.saturating_sub(1),
            SyntaxKind::LBrace => brace_depth = brace_depth.saturating_add(1),
            SyntaxKind::RBrace => {
                if paren_depth == 0 && brace_depth == 0 && bracket_depth == 0 {
                    // `Ident : <expr> }` — record-literal disposition.
                    return true;
                }
                brace_depth = brace_depth.saturating_sub(1);
            }
            SyntaxKind::LBracket => bracket_depth = bracket_depth.saturating_add(1),
            SyntaxKind::RBracket => bracket_depth = bracket_depth.saturating_sub(1),
            SyntaxKind::Comma => {
                if paren_depth == 0 && brace_depth == 0 && bracket_depth == 0 {
                    // `Ident : <expr> ,` — record-literal disposition.
                    return true;
                }
            }
            SyntaxKind::Arrow => {
                if paren_depth == 0 && brace_depth == 0 && bracket_depth == 0 {
                    // `Ident : <type-expr> ->` — match-arm shape; the
                    // enclosing brace is a match body, not a record.
                    return false;
                }
            }
            SyntaxKind::Eof => return false,
            _ => {}
        }
        idx += 1;
    }
    false
}
