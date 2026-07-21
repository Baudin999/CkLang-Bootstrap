//! Slice-29 productions: the `actor` declaration and its slot kinds.
//!
//! Grammar (from `docs/actors.md`):
//!
//! ```text
//! ActorDecl    ::= actor Ident { ActorMember* }
//! ActorMember  ::= ActorConst | SpawnSlot | ReceiveSlot
//!                | StateBlock | TestBlock | FnDecl
//! ActorConst   ::= const Ident = Expr
//! SpawnSlot    ::= fn? spawn ParamList ReturnType? EffectClause? Block
//! ReceiveSlot  ::= fn? receive GenericArgs ( Pattern ) ReturnType? EffectClause? Block
//! ```
//!
//! The lifecycle slots `despawn` / `http` are **ordinary `FnDecl`s**
//! (`fn despawn() { … }`, `fn http(…) { … }`), de-keyworded and recognized **by
//! name** at the accessor (`ck_syntax::ast::actors`) — owner decision,
//! 2026-07-21. `spawn` and `receive` keep distinct nodes/productions: `receive`
//! because its `<Msg>` is a generic-ARGUMENT (a concrete type / union dispatch
//! key) the text-less parser cannot route through the fn-generic-PARAMETER
//! grammar; `spawn` because it carries the `Actor<T>` producer + `::spawn` call
//! form (its de-keywording is bundled with the spawn-kernel slice). Both stay
//! token-routed and accept an optional leading `fn` for surface uniformity.
//!
//! There is **no `uses`/`<-` provider-binding slot**. An actor's effects come
//! from its slots' effect rows, and each effect resolves project-globally to
//! its one provider (selected per environment by infra-as-code config) — the
//! dependency graph is built callee-driven from effect rows, not declared
//! per actor. Binding is not a choice, so there is nothing to wire here.
//!
//! `StateBlock` and `TestBlock` are reused verbatim from slice 27
//! (`test_decl.rs`); `FnDecl` (despawn/http lifecycle slots + internal helpers)
//! is reused from slice 7. Two shape decisions:
//!
//! - **An actor-root `const` has no type annotation and no `;`** — unlike the
//!   module-level [`crate::SyntaxKind::ConstDecl`]. It is inside the actor
//!   (not at a module boundary), so the type is inferred, and it is a
//!   block-style slot, so it carries no statement terminator. This keeps the
//!   module-const gate (mandatory annotation + `;`) intact while matching
//!   every actor example in `docs/actors.md`.
//!
//! - **`despawn` / `http` parse through the ordinary `fn` production**; the
//!   `spawn` and `receive` productions are `pub(super)` so the slice-27 test
//!   block reuses them (all fn-shaped members flow through the `Fn` dispatch).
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
                "expected an actor member (`const`, `state`, `spawn`, `receive`, `test`, `fn`) or `}`",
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
            // `spawn` / `receive` keep keyword nodes (see module docs); each is
            // token-routed, bare or with an optional leading `fn` peeked via
            // `nth(1)` (never identifier text). `fn despawn` / `fn http` and
            // helpers fall through to the ordinary `FnDecl` production.
            SyntaxKind::Spawn => self.parse_spawn_slot(),
            SyntaxKind::Receive => self.parse_receive_slot(),
            SyntaxKind::State => self.parse_state_block(),
            SyntaxKind::Test => self.parse_test_block(),
            SyntaxKind::Fn if self.nth(1) == SyntaxKind::Spawn => self.parse_spawn_slot(),
            SyntaxKind::Fn if self.nth(1) == SyntaxKind::Receive => self.parse_receive_slot(),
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

    /// `fn? spawn ParamList ReturnType? EffectClause? Block` — a keyword slot
    /// ([`crate::SyntaxKind::SpawnSlot`]; see module docs). An **optional
    /// leading `fn`** is accepted. Reuses the `FnDecl` signature helpers
    /// (E0030..E0034); the body-open brace is E0110. `pub(super)` so the
    /// slice-27 test block reuses it.
    pub(super) fn parse_spawn_slot(&mut self) {
        self.builder.start_node(SyntaxKind::SpawnSlot);
        // Optional uniform-surface `fn` prefix — the router peeked `Spawn` at
        // `nth(1)`, so any leading `fn` here belongs to us.
        if self.at(SyntaxKind::Fn) {
            self.bump(); // consume `fn`
            self.eat_trivia();
        }
        self.bump(); // consume `spawn`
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

    /// `fn? receive GenericArgs ( Pattern ) ReturnType? EffectClause? Block` —
    /// a keyword slot ([`crate::SyntaxKind::ReceiveSlot`]; see module docs). The
    /// message type is the generic **argument** (`receive<CounterMsg>`, a
    /// concrete type / union); the binder is a single untyped slice-13
    /// [`crate::SyntaxKind::Pattern`] (`(msg)`, `(_)`), so it cannot reuse the
    /// typed param-list helper. An **optional leading `fn`** is accepted.
    /// `pub(super)` so the slice-27 test block reuses it.
    pub(super) fn parse_receive_slot(&mut self) {
        self.builder.start_node(SyntaxKind::ReceiveSlot);
        // Optional uniform-surface `fn` prefix — the router peeked `Receive` at
        // `nth(1)`, so any leading `fn` here belongs to us.
        if self.at(SyntaxKind::Fn) {
            self.bump(); // consume `fn`
            self.eat_trivia();
        }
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
