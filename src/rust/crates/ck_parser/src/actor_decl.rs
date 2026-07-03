//! Slice-29 productions: the `actor` declaration and its slot kinds.
//!
//! Grammar (from `docs/actors.md`):
//!
//! ```text
//! ActorDecl    ::= actor Ident { ActorMember* }
//! ActorMember  ::= ActorConst | SpawnSlot | ReceiveSlot
//!                | StateBlock | DespawnSlot | TestBlock | HttpSlot | FnDecl
//! ActorConst   ::= const Ident = Expr
//! SpawnSlot    ::= spawn   ParamList ReturnType? EffectClause? Block
//! DespawnSlot  ::= despawn ParamList ReturnType? EffectClause? Block
//! HttpSlot     ::= http    ParamList ReturnType? EffectClause? Block
//! ReceiveSlot  ::= receive GenericArgs ( Pattern ) ReturnType? EffectClause? Block
//! ```
//!
//! There is **no `uses`/`<-` provider-binding slot**. An actor's effects come
//! from its slots' effect rows, and each effect resolves project-globally to
//! its one provider (selected per environment by infra-as-code config) — the
//! dependency graph is built callee-driven from effect rows, not declared
//! per actor. Binding is not a choice, so there is nothing to wire here.
//!
//! `StateBlock` and `TestBlock` are reused verbatim from slice 27
//! (`test_decl.rs`); `FnDecl` (internal helpers) is reused from slice 7.
//! Three reuse / shape decisions:
//!
//! - **`receive` / `despawn` / `http` are hard keywords**, completing the
//!   actor-slot set that `actor` / `spawn` / `state` already opened. The
//!   parser holds no source text, and `despawn()` / `http(...)` are
//!   structurally identical at the token level (`Ident (`), so only a
//!   distinct keyword tells the parser which slot it is. `receive` also
//!   forces the issue — its binder `(msg)` / `(_)` is *untyped* (the type
//!   is the `<T>`), unlike the typed params of the other slots, so the
//!   parser must know it is in a `receive` before reaching the binder.
//!   (`seed`, the one remaining contextual modifier at the time of slice
//!   29, was likewise promoted to a hard keyword in slice 30 once its
//!   prior identifier uses were retired.)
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
//! Diagnostic codes introduced by this slice (E0102..E0111): see the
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
                "expected an actor member (`const`, `spawn`, `receive`, `state`, `despawn`, `test`, `http`, `fn`) or `}`",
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
            SyntaxKind::Spawn => self.parse_spawn_slot(),
            SyntaxKind::Receive => self.parse_receive_slot(),
            SyntaxKind::State => self.parse_state_block(),
            SyntaxKind::Despawn => self.parse_despawn_slot(),
            SyntaxKind::Test => self.parse_test_block(),
            SyntaxKind::Http => self.parse_http_slot(),
            SyntaxKind::Fn => self.parse_fn_decl(false),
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
            "E0109",
            "expected constant name (identifier) after `const`",
        );
        if self.expect(
            SyntaxKind::Eq,
            "E0111",
            "expected `=` in actor constant declaration",
        ) {
            self.parse_expr(0);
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
    /// E0110, shared across all four slots (same grammatical role).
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
            self.emit_error_at_cursor("E0110", "expected `{` to open actor slot body");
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
                "E0106",
                "expected `<...>` message-type arguments after `receive`",
            );
        }
        if self.expect(
            SyntaxKind::LParen,
            "E0107",
            "expected `(` to open receive binder",
        ) {
            self.parse_pattern();
            self.expect(
                SyntaxKind::RParen,
                "E0108",
                "expected `)` to close receive binder",
            );
        }
        // MA2b: a receive slot carries the same optional return-type +
        // effect-clause tail every other fn-shaped slot does (`receive<Cmd>
        // (msg) -> Unit effect Net { … }` — the actor's effect set is read
        // off its slots' rows, docs/actors.md; snake's `World.ck` writes
        // exactly this surface). Reuses the slice-7 helpers verbatim — no
        // new codes.
        self.eat_trivia();
        if self.at(SyntaxKind::Arrow) {
            self.parse_return_type();
        }
        self.eat_trivia();
        if self.at(SyntaxKind::Effect) {
            self.parse_effect_clause();
        }
        if self.at(SyntaxKind::LBrace) {
            self.parse_block();
        } else {
            self.emit_error_at_cursor("E0110", "expected `{` to open actor slot body");
        }
        self.builder.finish_node();
    }
}
