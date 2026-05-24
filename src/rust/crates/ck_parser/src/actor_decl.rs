//! Slice-29 productions: the `actor` declaration and its slot kinds.
//!
//! Grammar (from `docs/actors.md`):
//!
//! ```text
//! ActorDecl    ::= actor Ident { ActorMember* }
//! ActorMember  ::= ActorConst | UsesBlock | SpawnSlot | ReceiveSlot
//!                | StateBlock | DespawnSlot | TestBlock | HttpSlot | FnDecl
//! ActorConst   ::= const Ident = Expr
//! UsesBlock    ::= uses { (TypePath <- TypePath)* }
//! SpawnSlot    ::= spawn   ParamList ReturnType? EffectClause? Block
//! DespawnSlot  ::= despawn ParamList ReturnType? EffectClause? Block
//! HttpSlot     ::= http    ParamList ReturnType? EffectClause? Block
//! ReceiveSlot  ::= receive GenericArgs ( Pattern ) Block
//! ```
//!
//! `StateBlock` and `TestBlock` are reused verbatim from slice 27
//! (`test_decl.rs`); `FnDecl` (internal helpers) is reused from slice 7.
//! Three reuse / shape decisions:
//!
//! - **`receive` / `despawn` / `http` are hard keywords**, completing the
//!   actor-slot set that `actor` / `spawn` / `state` / `uses` already opened.
//!   Contextual recognition (the `seed` approach) is infeasible: the parser
//!   holds no source text, and `despawn()` / `http(...)` are structurally
//!   identical at the token level (`Ident (`), so only a distinct keyword
//!   tells the parser which slot it is. `receive` also forces the issue —
//!   its binder `(msg)` / `(_)` is *untyped* (the type is the `<T>`), unlike
//!   the typed params of the other slots, so the parser must know it is in a
//!   `receive` before reaching the binder.
//!
//! - **An actor-root `const` has no type annotation and no `;`** — unlike the
//!   module-level [`crate::SyntaxKind::ConstDecl`]. It is inside the actor
//!   (not at a module boundary), so the type is inferred, and it is a
//!   block-style slot, so it carries no statement terminator. This keeps the
//!   module-const gate (mandatory annotation + `;`) intact while matching
//!   every actor example in `docs/actors.md`.
//!
//! - **`spawn` / `despawn` / `http` share one production** (a leading keyword
//!   plus a [`crate::SyntaxKind::FnDecl`] signature and body), parameterised
//!   by the node kind, so the three slots are one grammar rule with three
//!   greppable node kinds. `receive` is separate because of its untyped
//!   binder. The slot productions are `pub(super)` so the slice-27 test block
//!   (`test { spawn ... receive ... despawn ... }`) reuses them.
//!
//! Productions live in their own file so `lib.rs` stays under the
//! architectural per-file line cap (R3).
//!
//! Diagnostic codes introduced by this slice (E0102..E0115): see the
//! canonical table in `docs/impl/03-parser.md#diagnostic-codes`. The
//! function-signature slots reuse the slice-7 codes (E0030..E0034) and the
//! block-close E0036; the receive binder reuses the slice-13 E0056.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    /// `actor Ident { ActorMember* }`. Caller asserts the cursor is at `actor`.
    pub(super) fn parse_actor_decl(&mut self) {
        self.builder.start_node(SyntaxKind::ActorDecl);
        self.bump(); // consume `actor`
        self.expect(
            SyntaxKind::Ident,
            "E0102",
            "expected actor name (identifier) after `actor`",
        );
        if self.at(SyntaxKind::LBrace) {
            self.parse_actor_body();
        } else {
            self.emit_error_at_cursor("E0103", "expected `{` after actor header");
        }
        self.builder.finish_node();
    }

    fn parse_actor_body(&mut self) {
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at_eof() {
                self.emit_error_at_cursor("E0104", "expected `}` to close actor body");
                return;
            }
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.try_parse_actor_member() {
                continue;
            }
            // Stray token — one diagnostic at the offending token, wrap it in
            // an Error node, keep scanning so multi-error recovery works.
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0105",
                "expected an actor member (`const`, `uses`, `spawn`, `receive`, `state`, `despawn`, `test`, `http`, `fn`) or `}`",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
    }

    /// Dispatch one actor-body member. Returns true if a production fired
    /// (caller should `continue`) and false on a stray token. Each production
    /// consumes its leading keyword unconditionally, so the body loop is
    /// guaranteed to make progress on a malformed member.
    fn try_parse_actor_member(&mut self) -> bool {
        match self.current() {
            SyntaxKind::Const => self.parse_actor_const(),
            SyntaxKind::Uses => self.parse_uses_block(),
            SyntaxKind::Spawn => self.parse_spawn_slot(),
            SyntaxKind::Receive => self.parse_receive_slot(),
            SyntaxKind::State => self.parse_state_block(),
            SyntaxKind::Despawn => self.parse_despawn_slot(),
            SyntaxKind::Test => self.parse_test_block(),
            SyntaxKind::Http => self.parse_http_slot(),
            SyntaxKind::Fn => self.parse_fn_decl(),
            _ => return false,
        }
        true
    }

    /// `const Ident = Expr` — an actor-root constant. No type annotation and
    /// no `;`, unlike the module-level `ConstDecl` (see this module's
    /// docstring). A missing value after `=` reuses the slice-10 E0048.
    fn parse_actor_const(&mut self) {
        self.builder.start_node(SyntaxKind::ActorConst);
        self.bump(); // consume `const`
        self.expect(
            SyntaxKind::Ident,
            "E0113",
            "expected constant name (identifier) after `const`",
        );
        if self.expect(
            SyntaxKind::Eq,
            "E0115",
            "expected `=` in actor constant declaration",
        ) {
            self.parse_expr(0);
        }
        self.builder.finish_node();
    }

    /// `uses { (TypePath <- TypePath)* }`. Caller asserts the cursor is at
    /// `uses`.
    fn parse_uses_block(&mut self) {
        self.builder.start_node(SyntaxKind::UsesBlock);
        self.bump(); // consume `uses`
        if self.at(SyntaxKind::LBrace) {
            self.parse_uses_block_body();
        } else {
            self.emit_error_at_cursor("E0106", "expected `{` to open uses block");
        }
        self.builder.finish_node();
    }

    fn parse_uses_block_body(&mut self) {
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at_eof() {
                self.emit_error_at_cursor("E0107", "expected `}` to close uses block");
                return;
            }
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.at(SyntaxKind::Ident) {
                self.parse_uses_binding();
                continue;
            }
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0108",
                "expected effect name (identifier) or `}` in uses block",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
    }

    /// `TypePath <- TypePath`. Caller validated the leading effect-name Ident.
    /// A missing provider after `<-` reuses the slice-5 E0019 ("expected
    /// type"); that the effect resolves to one `effect` declaration and the
    /// provider to a matching `mod X provides Effect` is a semantic check.
    fn parse_uses_binding(&mut self) {
        self.builder.start_node(SyntaxKind::UsesBinding);
        self.parse_type_path(); // the effect being bound
        if self.expect(
            SyntaxKind::LArrow,
            "E0109",
            "expected `<-` after effect name in uses binding",
        ) {
            self.eat_trivia();
            if self.at(SyntaxKind::Ident) {
                self.parse_type_path(); // the provider module
            } else {
                self.emit_error_at_cursor("E0019", "expected type");
            }
        }
        self.builder.finish_node();
    }

    /// `spawn ParamList ReturnType? EffectClause? Block`. `pub(super)` so the
    /// slice-27 test block reuses it.
    pub(super) fn parse_spawn_slot(&mut self) {
        self.parse_actor_method_slot(SyntaxKind::SpawnSlot);
    }

    /// `despawn ParamList ReturnType? EffectClause? Block`. `pub(super)` so the
    /// slice-27 test block reuses it.
    pub(super) fn parse_despawn_slot(&mut self) {
        self.parse_actor_method_slot(SyntaxKind::DespawnSlot);
    }

    /// `http ParamList ReturnType? EffectClause? Block`.
    fn parse_http_slot(&mut self) {
        self.parse_actor_method_slot(SyntaxKind::HttpSlot);
    }

    /// Shared body for the three function-shaped actor slots (`spawn`,
    /// `despawn`, `http`): a leading keyword, a typed param list, an optional
    /// return type and effect clause, and a block body. Reuses the `FnDecl`
    /// signature helpers verbatim (E0030..E0034); the body-open brace is
    /// E0114, shared across all four slots (same grammatical role).
    fn parse_actor_method_slot(&mut self, kind: SyntaxKind) {
        self.builder.start_node(kind);
        self.bump(); // consume the slot keyword
        if self.at(SyntaxKind::LParen) {
            self.parse_param_list();
        } else {
            self.emit_error_at_cursor("E0030", "expected `(` to open parameter list");
        }
        if self.at(SyntaxKind::Arrow) {
            self.parse_return_type();
        }
        if self.at(SyntaxKind::Effect) {
            self.parse_effect_clause();
        }
        if self.at(SyntaxKind::LBrace) {
            self.parse_block();
        } else {
            self.emit_error_at_cursor("E0114", "expected `{` to open actor slot body");
        }
        self.builder.finish_node();
    }

    /// `receive GenericArgs ( Pattern ) Block`. The message type is the
    /// generic argument (`receive<CounterMsg>`); the binder is a single
    /// untyped slice-13 [`crate::SyntaxKind::Pattern`] (`(msg)`, `(_)`), so
    /// `receive` cannot reuse the typed param-list helper. `pub(super)` so the
    /// slice-27 test block reuses it.
    pub(super) fn parse_receive_slot(&mut self) {
        self.builder.start_node(SyntaxKind::ReceiveSlot);
        self.bump(); // consume `receive`
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_args();
        } else {
            self.emit_error_at_cursor(
                "E0110",
                "expected `<...>` message-type arguments after `receive`",
            );
        }
        if self.expect(
            SyntaxKind::LParen,
            "E0111",
            "expected `(` to open receive binder",
        ) {
            self.parse_pattern();
            self.expect(
                SyntaxKind::RParen,
                "E0112",
                "expected `)` to close receive binder",
            );
        }
        if self.at(SyntaxKind::LBrace) {
            self.parse_block();
        } else {
            self.emit_error_at_cursor("E0114", "expected `{` to open actor slot body");
        }
        self.builder.finish_node();
    }
}
