//! Slice-27 productions: the `test` keyword's two grammatical roles —
//! a top-level `test fn` declaration and the bundled `test { }` mock
//! block inside an `effect` body.
//!
//! Grammar (locked in `docs/effects.md#the-test-block` and
//! `docs/effects.md#writing-tests`):
//!
//! ```text
//! TestDecl   ::= test FnDecl                       -- top-level test function
//!
//! TestBlock  ::= test { TestMember* }              -- mock block in an effect body
//! TestMember ::= StateBlock | FnDecl | SeedFn
//! StateBlock ::= state { StateField* }
//! StateField ::= Ident : TypeExpr = Expr
//! SeedFn     ::= seed FnDecl                        -- `seed` is a hard keyword from slice 30
//! ```
//!
//! Three reuse decisions keep the production small:
//!
//! - **A test function is a `fn` with a `test` marker.** `parse_test_decl`
//!   consumes the `test` keyword and delegates to [`parse_fn_decl`], so the
//!   param-list / return-type / effect-clause / block helpers are reused
//!   verbatim and the [`SyntaxKind::TestDecl`] wrapper is the only new
//!   shape. Same for a test-block operation body (a bare [`SyntaxKind::FnDecl`])
//!   and a [`SyntaxKind::SeedFn`] (`seed` keyword + `FnDecl`). Unlike an
//!   [`SyntaxKind::EffectOp`] signature, a test-block `fn` has a body.
//!
//! - **`seed` is a hard keyword (slice 30).** The earlier "contextual
//!   identifier" rule (slice 27) rested on two documented uses of `seed`
//!   as an ordinary `Ident` — a record field (`seed: u64`) and a
//!   member-access path (`l.seed.clear()`) — that have since been
//!   recognised as design drift and removed (`TestStarted.seed` was
//!   renamed to `rnd_seed`, and `seed fn`s are precedence-marked auto-run
//!   setup that tests never reach into). With both identifier positions
//!   gone, `seed` is promoted to a keyword in `ck_lex`'s table and the
//!   parser dispatches on [`SyntaxKind::Seed`] directly rather than the
//!   `Ident fn` lookahead. The CST shape is unchanged: `SeedFn` still
//!   wraps a `FnDecl`.
//!
//! - **A state field is a binding with a mandatory value.** `Ident : T = E`
//!   mirrors [`ConstDecl`]: a mock's storage must be initialized to be a
//!   working in-memory implementation, so the `= Expr` is grammatically
//!   required (E0100), not optional.
//!
//! Productions live in their own file so `lib.rs` stays under the
//! architectural per-file line cap (R3). The shared cursor / builder /
//! diagnostic helpers and the `parse_fn_decl` / `parse_type_expr` /
//! `parse_expr` productions on [`crate::Parser`] are reused unchanged.
//!
//! Diagnostic codes introduced by this slice (E0092..E0100): see the
//! canonical table in `docs/impl/03-parser.md#diagnostic-codes`.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    /// Top-level `test fn Name ...`. Caller asserts the cursor is at `test`.
    pub(super) fn parse_test_decl(&mut self) {
        self.builder.start_node(SyntaxKind::TestDecl);
        self.bump(); // consume `test`
        if self.at(SyntaxKind::Fn) {
            // A test function is the same `fn` as any other, prefixed by
            // `test`; the nested `FnDecl` carries every signature slot and
            // the body, so the AST projection reads the inner node.
            self.parse_fn_decl(false);
        } else {
            self.emit_error_at_cursor(
                "E0092",
                "expected `fn` after `test` (a test function is `test fn name(...)`)",
            );
        }
        self.builder.finish_node();
    }

    /// `test { ... }` mock block. Caller asserts the cursor is at `test`.
    /// Reused by `effect_decl.rs`; slice 29 extends the member dispatch
    /// with actor slots when actor bodies land.
    pub(super) fn parse_test_block(&mut self) {
        self.builder.start_node(SyntaxKind::TestBlock);
        self.bump(); // consume `test`
        if self.at(SyntaxKind::LBrace) {
            self.parse_test_block_body();
        } else {
            self.emit_error_at_cursor("E0093", "expected `{` to open test block");
        }
        self.builder.finish_node();
    }

    fn parse_test_block_body(&mut self) {
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at_eof() {
                self.emit_error_at_cursor("E0094", "expected `}` to close test block");
                return;
            }
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.at(SyntaxKind::State) {
                self.parse_state_block();
                continue;
            }
            // Actor test blocks mirror the actor surface: `spawn` / `receive`
            // are token-routed keyword slots (bare or with an optional leading
            // `fn`, peeked via `nth(1)`); `fn despawn` / `fn http` fall through
            // to the `fn` production. (An effect test block never carries these
            // — that an actor block does is a later semantic check, the same
            // superset-accept stance the parser takes everywhere.)
            if self.at(SyntaxKind::Spawn)
                || (self.at(SyntaxKind::Fn) && self.nth(1) == SyntaxKind::Spawn)
            {
                self.parse_spawn_slot();
                continue;
            }
            if self.at(SyntaxKind::Receive)
                || (self.at(SyntaxKind::Fn) && self.nth(1) == SyntaxKind::Receive)
            {
                self.parse_receive_slot();
                continue;
            }
            if self.at(SyntaxKind::Fn) {
                // A test-block operation body is a full function (signature
                // plus block) — including the `fn despawn` / `fn http`
                // lifecycle slots — unlike an effect-declaration signature.
                self.parse_fn_decl(false);
                continue;
            }
            if self.at(SyntaxKind::Seed) {
                self.parse_seed_fn();
                continue;
            }
            // Stray token — one diagnostic at the offending token, wrap it
            // in an Error node, keep scanning so multi-error recovery works.
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0095",
                "expected a test member (`state`, `fn`, `seed fn`, `spawn`, `receive`) or `}`",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
    }

    /// `seed fn ...`. Caller asserts the cursor is at the `seed` keyword;
    /// the inner `parse_fn_decl` lands on the `fn` that must follow it.
    fn parse_seed_fn(&mut self) {
        self.builder.start_node(SyntaxKind::SeedFn);
        self.bump(); // consume the `seed` keyword
        self.parse_fn_decl(false);
        self.builder.finish_node();
    }

    /// `state { ... }`. Caller asserts the cursor is at `state`. `pub(super)`
    /// because slice 29's actor body reuses it verbatim — an actor `state`
    /// block is the same shape as an effect-mock `state` block.
    pub(super) fn parse_state_block(&mut self) {
        self.builder.start_node(SyntaxKind::StateBlock);
        self.bump(); // consume `state`
        if self.at(SyntaxKind::LBrace) {
            self.parse_state_block_body();
        } else {
            self.emit_error_at_cursor("E0096", "expected `{` to open state block");
        }
        self.builder.finish_node();
    }

    fn parse_state_block_body(&mut self) {
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at_eof() {
                self.emit_error_at_cursor("E0097", "expected `}` to close state block");
                return;
            }
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.at(SyntaxKind::Ident) {
                self.parse_state_field();
                continue;
            }
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0098",
                "expected field name (identifier) or `}` in state block",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
    }

    fn parse_state_field(&mut self) {
        // Caller validated the leading field-name Ident.
        self.builder.start_node(SyntaxKind::StateField);
        self.bump(); // consume field-name Ident
        self.expect(
            SyntaxKind::Colon,
            "E0099",
            "expected `:` after state field name",
        );
        self.parse_type_expr();
        // Mandatory initial value, by analogy with `const`: a state field is
        // a binding and a working mock needs its storage initialized. A
        // missing `=` stops the value parse; the slice-10 E0048 covers a
        // missing RHS after a present `=`.
        if self.expect(
            SyntaxKind::Eq,
            "E0100",
            "expected `=` to give the state field an initial value",
        ) {
            self.parse_expr(0);
        }
        // Optional trailing comma between fields — same convention as record
        // fields (no eat_trivia first; trivia goes to the parent so the
        // field's span ends at its last significant token).
        if self.at(SyntaxKind::Comma) {
            self.bump();
        }
        self.builder.finish_node();
    }
}
