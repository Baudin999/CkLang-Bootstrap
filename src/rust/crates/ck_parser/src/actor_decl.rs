//! Slice-29 productions: the `actor` declaration and its slot kinds.
//!
//! Grammar (from `docs/actors.md`):
//!
//! ```text
//! ActorDecl    ::= actor Ident ProvidesClause? { ActorMember* }
//! ActorMember  ::= ActorConst | ReceiveSlot
//!                | LetStmt | TestBlock | FnDecl
//! ActorConst   ::= const Ident = Expr
//! ReceiveSlot  ::= fn? receive GenericArgs ( Pattern ) ReturnType? EffectClause?
//!                  ConcurrencyClause? Block
//! ConcurrencyClause ::= concurrency IntLit
//! ```
//!
//! An actor-scope `LetStmt` (`let mut count: u8 = 0::u8;`) is the actor's
//! persistent state (`plan_actor_state.md` §2) — the ordinary `let mut`
//! production, reused verbatim; only the scope differs. This surface RETIRED
//! the actor-scope `state { }` block (owner, 2026-07-23); `state { }` survives
//! only inside effect/test mock blocks (`test_decl.rs`).
//!
//! The lifecycle slots `spawn` / `despawn` / `http` are **ordinary `FnDecl`s**
//! (`fn spawn() { … }`, `fn despawn() { … }`, `fn http(…) { … }`), de-keyworded
//! and recognized **by name** at the accessor (`ck_syntax::ast::actors`) — owner
//! decision, 2026-07-21 (spawn at the spawn-kernel slice). `<Actor>::spawn()` is
//! an ordinary path call (no `SpawnExpr`). Only `receive` keeps a distinct
//! node/production: its `<Msg>` is a generic-ARGUMENT (a concrete type / union
//! dispatch key) the text-less parser cannot route through the
//! fn-generic-PARAMETER grammar; it stays token-routed and accepts an optional
//! leading `fn` for surface uniformity.
//!
//! **`actor Name provides Effect { … }` is the ACTOR PROVIDER form** (slice
//! 3c-i, 2026-08-13) — `docs/effects.md` · "Module providers vs actor
//! providers": the module form is for a provider that is pure behaviour, the
//! actor form for one that needs its own state, mailbox or supervision. Until
//! this landed the parser knew `provides` only on a `mod` header and stopped at
//! the keyword on an actor head (E0103 + an E0013 cascade), leaving the rest of
//! the file unparsed — the gap `tests/corpus/todo_effect` and
//! `tests/corpus/snake` had declared in their `trap.md`s. It reuses
//! [`crate::Parser::parse_provides_clause`] verbatim, so there is one clause
//! production and one CST shape, not two.
//!
//! There is **no `uses`/`<-` provider-binding slot**. An actor's effects come
//! from its slots' effect rows, and each effect resolves project-globally to
//! its one provider (selected per environment by infra-as-code config) — the
//! dependency graph is built callee-driven from effect rows, not declared
//! per actor. Binding is not a choice, so there is nothing to wire here.
//!
//! `TestBlock` is reused verbatim from slice 27 (`test_decl.rs`; `state { }`
//! survives only inside effect/test mock blocks); `FnDecl` (spawn/despawn/http
//! lifecycle slots + internal helpers) is reused from slice 7. Two shape
//! decisions:
//!
//! - **An actor-root `const` has no type annotation and no `;`** — unlike the
//!   module-level [`crate::SyntaxKind::ConstDecl`]. It is inside the actor
//!   (not at a module boundary), so the type is inferred, and it is a
//!   block-style slot, so it carries no statement terminator. This keeps the
//!   module-const gate (mandatory annotation + `;`) intact while matching
//!   every actor example in `docs/actors.md`.
//!
//! - **`spawn` / `despawn` / `http` parse through the ordinary `fn`
//!   production**; the `receive` production is `pub(super)` so the slice-27
//!   test block reuses it (all fn-shaped members flow through the `Fn`
//!   dispatch).
//!
//! Productions live in their own file so `lib.rs` stays under the
//! architectural per-file line cap (R3).
//!
//! Diagnostic codes introduced by this slice (E0102..E0111, plus E0113 for the
//! `concurrency` tail clause's slot count): see the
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
        // Optional `provides Effect` — the ACTOR provider form. A provider that
        // needs its own state cannot be a `mod` (a module has no state: a
        // module-level `let mut` is E0013), so the effect's implementation has
        // to live somewhere that does, and the only such unit is an actor.
        // Same clause node, same production as the module header's, so the
        // provider table reads one shape rather than two.
        self.eat_trivia();
        if self.at(SyntaxKind::Provides) {
            self.parse_provides_clause();
            self.eat_trivia();
        }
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
                "expected an actor member (`const`, `let mut`, `receive`, `test`, `fn`) or `}`",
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
            // `receive` keeps its keyword node (see module docs): token-routed,
            // bare or with an optional leading `fn` peeked via `nth(1)` (never
            // identifier text). `fn spawn` / `fn despawn` / `fn http` and
            // helpers fall through to the ordinary `FnDecl` production.
            SyntaxKind::Receive => self.parse_receive_slot(),
            // An actor-scope `let mut` binding — the actor's persistent state
            // (`plan_actor_state.md` §2: any name, any number, record or scalar;
            // this production RETIRES the actor-scope `state { }` block). Reuses
            // the ordinary statement production verbatim: the binding IS a
            // `let mut`, only its scope differs (§0's one rule).
            SyntaxKind::Let => self.parse_let_stmt(),
            SyntaxKind::Test => self.parse_test_block(),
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
        // D2 (owner, 2026-08-11): the mailbox depth is a TAIL CLAUSE on the slot,
        // after the effect row — `receive<Inc>(m: Inc) -> Unit effect Log
        // concurrency 12 { … }`. Not a generic argument: `<…>` already carries the
        // dispatch key, and a value beside a type there would make one list of two
        // unrelated things. Omitted means 4 (the desugar's default), so every
        // existing slot keeps its meaning.
        self.eat_trivia();
        if self.at(SyntaxKind::Concurrency) {
            self.parse_concurrency_clause();
        }
        if self.at(SyntaxKind::LBrace) {
            self.parse_block();
        } else {
            self.emit_error_at_cursor("E0110", "expected `{` to open actor slot body");
        }
        self.builder.finish_node();
    }

    /// `concurrency IntLit` — the receive slot's mailbox-depth tail clause
    /// (D2). The value is a bare integer literal: it is a compile-time bound,
    /// so no expression, no annotation, no `::usize`. E0113 on anything else;
    /// the clause node still closes, so the body after it parses normally and
    /// the desugar falls back to the default 4.
    fn parse_concurrency_clause(&mut self) {
        self.builder.start_node(SyntaxKind::ConcurrencyClause);
        self.bump(); // consume `concurrency`
        self.eat_trivia();
        self.expect(
            SyntaxKind::IntLit,
            "E0113",
            "expected an integer slot count after `concurrency` (`concurrency 12`) — the \
             mailbox depth is a compile-time bound, not an expression",
        );
        self.builder.finish_node();
    }
}
