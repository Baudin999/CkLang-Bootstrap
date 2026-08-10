//! Slice-7 productions: `fn` declaration; slice-11 wires real block
//! structure into the body.
//!
//! The grammar (locked in `docs/syntax.md#function-declaration-rules`) is
//!
//! ```text
//! fn Name <Generics>? ( Params ) ReturnType? EffectClause? Block
//! Block ::= { Expr? }                       -- slice 11
//! ```
//!
//! Slice 7 shipped the signature plus a brace-balanced placeholder body;
//! slice 11 replaces that placeholder with a real [`parse_block`] that
//! threads the slice-10 Pratt expression parser into the trailing-expression
//! slot. Statements (`let`, `defer`, `return`, `assert`) arrive in
//! slice 12; until then, a block holds at most one trailing expression
//! and an empty block (`{}`) is the well-formed no-op body.
//!
//! [`parse_block`] is `pub(super)` so [`super::expr`] can call it for the
//! "block-as-primary" expression case (`{ x }` in value position). The
//! same production serves both fn bodies and primary expressions — one
//! grammar rule, one CST shape, per the four-symbol uniformity principle
//! in `docs/syntax.md`.
//!
//! Productions live in their own file so `lib.rs` stays under the
//! architectural per-file line cap (R3). The shared cursor / builder /
//! diagnostic helpers on [`crate::Parser`] are reused unchanged: this
//! module only adds `parse_fn_decl` and its private helpers.
//!
//! Diagnostic codes introduced by slice 7: see the table in the crate
//! root docstring and `docs/impl/03-parser.md`. Slice 11 generalizes
//! E0036's message from "function body" to "block" — the code is shared
//! across every block-close site since the production is now shared.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    /// Parse a `fn` declaration. `allow_bodyless` controls whether a
    /// signature with no `{ … }` body is accepted: module-level `fn`s pass
    /// `true` (a bodyless `fn` is an **abstract declaration** — an
    /// intrinsic / operation signature, structurally the signature-only
    /// shape a trait method already has), while `impl`, `actor`, and `test`
    /// methods pass `false` (an implementation, message handler, or test
    /// must carry a body, so a missing one is E0035). Name resolution
    /// treats the body as optional either way (`resolve_fn`), so a bodyless
    /// `FnDecl` resolves its signature and skips the body.
    ///
    /// A third body shape is the **intrinsic body** `= intrinsic` (a floor
    /// function whose body is a backend intrinsic, not CkLang). It is legal
    /// exactly where a bodyless `fn` is — module level (`allow_bodyless`) —
    /// and reuses the same E0035 path to reject it inside `impl` / `actor` /
    /// `test`. It is *distinct* from a bodyless `fn`: a bodyless `fn` carries
    /// no body at all and means *abstract declaration*; `= intrinsic` is a
    /// present-but-non-CkLang body the registry check (E0309) validates.
    ///
    /// A fourth, general body shape is `= expr` (owner ruling 2026-07-17,
    /// `plan_traits.md` §2): unlike `= intrinsic`, a general expression body
    /// is a real fn body — the same thing a `{ … }` block is, just spelled
    /// as one expression — so it is legal **everywhere** a fn body is,
    /// `allow_bodyless` or not. Only `= intrinsic` stays gated to module
    /// level; `= expr` never triggers E0035.
    pub(super) fn parse_fn_decl(&mut self, allow_bodyless: bool) {
        self.builder.start_node(SyntaxKind::FnDecl);
        self.bump(); // consume `fn`
        // `rec<N>` recursion-depth marker sits between `fn` and the name — a
        // NEW slot, distinct from ordinary generics which come *after* the name
        // (`fn name<T>`). `rec<N>` reserves `N + 1` stack frames (FS5.2,
        // docs/impl/memory-model/arenas.md). A plain `fn` has no marker (depth 0).
        if self.at(SyntaxKind::Rec) {
            self.parse_rec_bound();
        }
        // Name slot: an ordinary identifier, or a contextual-name keyword
        // (`not`) accepted as an identifier here (owner 2026-07-18) — this
        // covers `fn not(...)` in a module-level fn and in an `impl` method
        // (both routed through `parse_fn_decl`), e.g. `impl Not<Bool>`.
        self.expect_name("E0029", "expected function name (identifier) after `fn`");
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_params();
        }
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
        if self.at(SyntaxKind::Where) {
            self.parse_where_clause();
        }
        // Body-form strategy: one of `{ … }` block, a `= …` equals body, or no
        // body (an abstract/header declaration). Classified from the head token
        // so each arm is a single production call ([`FnBodyForm`]).
        match FnBodyForm::at(self) {
            FnBodyForm::Block => self.parse_block(),
            FnBodyForm::Eq => {
                // `= …` splits into two forms with different legality (owner
                // ruling 2026-07-17, `plan_traits.md` §2): `= expr` is a real
                // fn body — legal everywhere a fn body is, `impl`/`actor`/
                // `test` included — while `= intrinsic` names a floor machine
                // op and stays module-level-only, reusing the same E0035 path
                // that rejects a missing body. Peek past the `=` to tell them
                // apart before deciding whether to error; the tokens are
                // consumed either way (via `parse_eq_body`) so the CST stays
                // byte-complete.
                let is_intrinsic = self.nth(1) == SyntaxKind::Intrinsic;
                if !allow_bodyless && is_intrinsic {
                    self.emit_error_at_cursor("E0035", "expected `{` to open function body");
                }
                self.parse_eq_body();
            }
            FnBodyForm::Missing => {
                if !allow_bodyless {
                    self.emit_error_at_cursor("E0035", "expected `{` to open function body");
                }
            }
        }
        self.builder.finish_node();
    }

    /// Parse a `= …` equals body. Caller asserts the cursor is at `=`. After
    /// the `=`, the reserved `intrinsic` keyword opens a floor-intrinsic body
    /// ([`Self::parse_intrinsic_body`]); anything else is the general
    /// expression body `= expr` ([`Self::parse_expr_body`], owner 2026-07-11)
    /// whose expr is the function body and is type-checked against `R`.
    fn parse_eq_body(&mut self) {
        // Peek past the `=` to pick the strategy; the chosen production consumes
        // the `=` itself so its node spans the whole `= …`.
        if self.nth(1) == SyntaxKind::Intrinsic {
            self.parse_intrinsic_body();
        } else {
            self.parse_expr_body();
        }
    }

    /// Parse a general expression body `= expr` (`fn f(...) -> R = expr`, owner
    /// 2026-07-11). Wraps the `=` token plus the body expression in an
    /// [`SyntaxKind::ExprBody`] node; the expr is the function's body. Caller
    /// asserts the cursor is at `=`. Matches the `= intrinsic` termination — no
    /// trailing `;`.
    pub(super) fn parse_expr_body(&mut self) {
        self.builder.start_node(SyntaxKind::ExprBody);
        self.bump(); // consume `=`
        // A record literal after `=` is unambiguous — there is no control-flow
        // head here — so the record-literal restriction lifts.
        self.with_record_literal(|p| p.parse_expr(0));
        self.builder.finish_node();
    }

    /// Parse a `= intrinsic` body. Caller asserts the cursor is at `=`. Wraps
    /// the `=` and the reserved `intrinsic` keyword in an [`SyntaxKind::IntrinsicBody`]
    /// node; the floor *target* the call lowers to is never named in source —
    /// it lives in the compiler-internal registry (`ck_resolve`), so a
    /// bootstrap target swap needs no `.ck` edit. A `=` followed by anything
    /// other than `intrinsic` is **E0119** (recovery only — [`Self::parse_eq_body`]
    /// dispatches the general `= expr` form before this is reached).
    fn parse_intrinsic_body(&mut self) {
        self.builder.start_node(SyntaxKind::IntrinsicBody);
        self.bump(); // consume `=`
        self.expect(
            SyntaxKind::Intrinsic,
            "E0119",
            "expected `intrinsic` after `=` to mark a floor-intrinsic body",
        );
        // Slice 1 (intrinsics): the opcode is named in source —
        // `= intrinsic.<opcode>(args)`. A `.`-member on the `intrinsic` keyword
        // captures the machine opcode identifier (emitted verbatim by codegen,
        // never a name→opcode table), then a parenthesized argument list. The
        // `= intrinsic` bare form (no `.opcode`) is still accepted for recovery,
        // but every live floor body in `Floor.ck` carries the opcode.
        if self.at(SyntaxKind::Dot) {
            self.bump(); // consume `.`
            self.expect(
                SyntaxKind::Ident,
                "E0124",
                "expected an opcode identifier after `intrinsic.`",
            );
            if self.at(SyntaxKind::LParen) {
                self.parse_arg_list();
            } else {
                self.emit_error_at_cursor(
                    "E0125",
                    "expected `(` to open the intrinsic opcode argument list",
                );
            }
        }
        self.builder.finish_node();
    }

    /// Parse the `rec < IntLit >` recursion-depth marker. Caller asserts the
    /// cursor is at `rec`. Wraps `rec`, `<`, the depth literal, and `>` in a
    /// [`SyntaxKind::RecBound`] node so [`crate::FnDecl::recursion_depth`] reads
    /// the `N` back off it. `N` is an integer literal (the depth bound): the fn
    /// reserves `N + 1` stack frames. Each token is consumed unconditionally so
    /// the CST stays byte-complete and the following name/params still parse on a
    /// malformed marker.
    ///
    /// Diagnostics (FS5.2): a missing `<` after `rec` is **E0120**, a missing
    /// depth literal is **E0121**, a missing `>` is **E0122** — three distinct
    /// slots, three codes, per the per-code stable-message rule.
    fn parse_rec_bound(&mut self) {
        self.builder.start_node(SyntaxKind::RecBound);
        self.bump(); // consume `rec`
        if self.at(SyntaxKind::LAngle) {
            self.bump(); // consume `<`
        } else {
            self.emit_error_at_cursor(
                "E0120",
                "expected `<` after `rec` to open the recursion-depth bound",
            );
        }
        self.expect(
            SyntaxKind::IntLit,
            "E0121",
            "expected an integer recursion-depth bound in `rec<…>`",
        );
        if self.at(SyntaxKind::RAngle) {
            self.bump(); // consume `>`
        } else {
            self.emit_error_at_cursor(
                "E0122",
                "expected `>` to close the recursion-depth bound `rec<…>`",
            );
        }
        self.builder.finish_node();
    }

    /// `where TypeExpr is TypeExpr (, TypeExpr is TypeExpr)*` — the generic
    /// constraint clause (Q6 lock 2026-05-29, docs/traits.md). Sits between
    /// the effect clause and the body `{` on a [`SyntaxKind::FnDecl`]:
    /// `fn capacity<T>(c: T) -> Size where T is Sized<_, _> { ... }`. Each
    /// predicate is a `TypeExpr Is TypeExpr` triple kept flat under
    /// [`SyntaxKind::WhereClause`]; the bound's `_` placeholders parse as
    /// wildcard generic args (`parse_generic_args`). A missing `is` emits
    /// **E0118**; a missing type on either side reuses E0019. The leading
    /// `where` is consumed unconditionally, and each predicate's `is` /
    /// comma loop always advances, so the production cannot stall before
    /// the body brace.
    fn parse_where_clause(&mut self) {
        self.builder.start_node(SyntaxKind::WhereClause);
        self.bump(); // consume `where`
        loop {
            self.parse_type_expr_single(); // constrained type (`T`)
            self.eat_trivia();
            if self.at(SyntaxKind::Is) {
                self.bump(); // consume `is`
            } else {
                self.emit_error_at_cursor("E0118", "expected `is` in where clause");
            }
            // The bound is an ENUMERATED list of legal types (slice 1 /
            // `Floor.ck`): `T is i8 or i16 or … or u64`. `parse_type_expr` folds
            // the `or`-list into a `UnionType`, exactly the shape a type-position
            // union takes, so the bound reads back as one `TypeRef`. A single
            // bound (`T is Show`) stays a bare `TypeExpr`.
            self.parse_type_expr(); // the bound (`i8 or … or u64`, `Sized<_, _>`)
            self.eat_trivia();
            // Predicates are separated by `,` OR `and` — `where From is … and To
            // is …` (multi-param leaf coercions, `Floor.ck:139`). `and` is
            // constraint-only (never a type-position operator), so it can only
            // introduce the next predicate here.
            if self.at(SyntaxKind::Comma) || self.at(SyntaxKind::And) {
                self.bump();
                continue;
            }
            break;
        }
        self.builder.finish_node();
    }

    // `parse_param_list`, `parse_return_type`, and `parse_effect_clause` are
    // shared with the trait-method production in `trait_decl.rs`: a trait
    // method's signature is structurally a `FnDecl` minus the body, and
    // re-implementing the productions would split the grammatical contract
    // across two files. They are `pub(super)` (not module-private) so the
    // sibling module can reuse them — the slot semantics are identical, so
    // the diagnostic codes (E0030..E0034) carry the same meaning whether the
    // caller is a free function or a trait method.
    pub(super) fn parse_param_list(&mut self) {
        self.builder.start_node(SyntaxKind::ParamList);
        self.bump(); // consume `(`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RParen) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0033", "expected `)` to close parameter list");
                break;
            }
            if self.at(SyntaxKind::Ident) {
                self.parse_param();
                continue;
            }
            // Stray token inside the param list — mirror the record-body
            // recovery: emit one diagnostic at the offending token, wrap
            // it in an Error node, keep scanning so multi-error recovery
            // works.
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0031",
                "expected parameter name (identifier) or `)`",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
        self.builder.finish_node();
    }

    fn parse_param(&mut self) {
        self.builder.start_node(SyntaxKind::Param);
        self.bump(); // consume parameter-name Ident (validated by caller)
        // A param has a mandatory type annotation: no inference at function
        // boundaries per the no-overload / no-default rule from
        // `docs/syntax.md#function-declaration-rules`. The colon code is
        // distinct from the record-field E0018 because the grammatical
        // slot is distinct (function parameter vs record field), keeping
        // the per-code stable-message invariant intact.
        self.expect(
            SyntaxKind::Colon,
            "E0032",
            "expected `:` after parameter name",
        );
        self.parse_type_expr();
        // Trailing comma between params — same convention as record fields
        // and data variants (no eat_trivia first; trivia goes to the
        // parent so the param's span ends at its last significant token).
        if self.at(SyntaxKind::Comma) {
            self.bump();
        }
        self.builder.finish_node();
    }

    pub(super) fn parse_return_type(&mut self) {
        // `-> TypeExpr`. The arrow + type are wrapped so the AST projection
        // has one `return_type()` accessor returning `Option<TypeExpr>`.
        // E0019 covers a missing type after `->`, emitted by parse_type_expr.
        self.builder.start_node(SyntaxKind::ReturnType);
        self.bump(); // consume `->`
        self.parse_type_expr();
        self.builder.finish_node();
    }

    pub(super) fn parse_effect_clause(&mut self) {
        // `effect Ident (, Ident)*` per docs/effects.md#using-effects. Slice
        // 7 captures the names; the resolver validates them against the
        // effect-declaration set in a later slice.
        self.builder.start_node(SyntaxKind::EffectClause);
        self.bump(); // consume `effect`
        loop {
            if !self.expect(
                SyntaxKind::Ident,
                "E0034",
                "expected effect name (identifier) after `effect`",
            ) {
                break;
            }
            if self.at(SyntaxKind::Comma) {
                self.bump();
                continue;
            }
            break;
        }
        self.builder.finish_node();
    }

    /// Parse a `Block`. Caller asserts the cursor is at `{`.
    ///
    /// Grammar (slice 16):
    ///
    /// ```text
    /// Block       ::= { Stmt* Expr? }
    /// Stmt        ::= LetStmt | ExprStmt
    ///               | TrapStmt | DeferStmt | ReturnStmt
    ///               | ForStmt
    /// LetStmt     ::= let Pattern = Expr ;
    /// ExprStmt    ::= Expr ;
    /// TrapStmt   ::= trap ( Pattern ) Block
    /// DeferStmt   ::= defer Expr ;
    /// ReturnStmt  ::= return Expr? ;
    /// ForStmt     ::= for Pattern in Expr Block
    /// ```
    ///
    /// There is no `assert` statement: `Assert::guard(p)` /
    /// `Assert::check(p, hint)` are ordinary call-expressions parsed as
    /// `ExprStmt` (see `docs/assert.md`).
    ///
    /// Empty block (`{}`) is well-formed. The trailing `Expr?` is the
    /// implicit-return slot per `docs/syntax.md#statements` and the
    /// `project_cklang` memory; it has no `;`, which is exactly how
    /// the loop distinguishes it from an `ExprStmt`. Slice 15 added
    /// the four keyword-introduced statement forms — `trap`, `defer`,
    /// `return` — to the dispatch below; slice 16 added
    /// `for`, closing the cascade. Each consumes its leading keyword
    /// unconditionally so the loop is guaranteed to make progress
    /// even on a malformed body.
    ///
    /// Re-used by [`super::expr`] for the "block-as-primary" case in
    /// value position (`{ x }` as an expression).
    pub(super) fn parse_block(&mut self) {
        self.builder.start_node(SyntaxKind::Block);
        self.bump(); // consume `{`
        // A block body is a delimited group: inside it a `{` after a path is
        // a record literal again, so clear any control-flow-head record
        // restriction for the whole body (e.g. `if c { f(Oops {}) } …`).
        self.with_record_literal(Self::parse_block_body);
        self.builder.finish_node();
    }

    /// Try to dispatch to a statement-keyword production. Returns true
    /// if a production fired (caller should `continue` the block loop)
    /// and false if the cursor is not at a statement keyword (caller
    /// should fall through to the speculative expression parse).
    ///
    /// Each production consumes its leading keyword unconditionally, so
    /// the block loop is guaranteed to make progress on a malformed
    /// body. The dispatch sits ahead of the speculative expression
    /// parse because `trap`/`defer`/`return` are not in the
    /// slice-10 primary set — falling through would fire E0048 and
    /// never enter the slot-specific production. `let` joined the same
    /// dispatch in slice 12 for the same reason. `Assert::*` is *not*
    /// here: it is a path-expression call, handled by the speculative
    /// expression parse like any other call.
    fn try_parse_stmt_keyword(&mut self) -> bool {
        match self.current() {
            SyntaxKind::Let => self.parse_let_stmt(),
            SyntaxKind::Trap => self.parse_trap_stmt(),
            SyntaxKind::Defer => self.parse_defer_stmt(),
            SyntaxKind::Return => self.parse_return_stmt(),
            SyntaxKind::For => self.parse_for_stmt(),
            // MA1.1b: `while<N>` is a block-bodied statement beside `for` —
            // the closing `}` terminates it, no `;` (docs/syntax.md §Loops).
            SyntaxKind::While => self.parse_while_stmt(),
            _ => return false,
        }
        true
    }

    /// Did the expression the block loop just parsed end as a
    /// **`BlockExprStmt`** — an `if` / `match` in statement position, whose
    /// closing `}` is its own terminator (`docs/syntax.md` §Statements)?
    ///
    /// `head` is the token the expression started on. Three conditions, and
    /// each rules out a shape the other two admit:
    ///
    /// - **`head` is `if` / `match`** — the two brace-terminated primaries.
    ///   `for` / `while` never reach here (they are statement productions
    ///   dispatched by [`Self::try_parse_stmt_keyword`]), and a bare block or
    ///   a record literal is not a statement form.
    /// - **the parse ENDED on `}`** — `if c { 1 } else { 2 } + n` starts with
    ///   `if` but ends on `n`; it is an ordinary `Expr` and still needs its
    ///   `;`. Likewise `match x { … }.field`. Only the token the production
    ///   finished on can tell these from the statement shape.
    /// - **the next token starts another statement** — not `;` (the
    ///   [`SyntaxKind::ExprStmt`] arm below takes it, so the `;` spelling
    ///   stays legal), not `}` (the block's trailing-expression slot: an `if`
    ///   in the tail position IS the block's value), and not `Eof` (an
    ///   unclosed block — the caller's E0036 is the right report).
    ///
    /// Owner ruling, 2026-08-10: `;` after the `}` is OPTIONAL, not
    /// forbidden. `catch` / `for` / `while` already self-terminate on their
    /// brace; this extends the same law to the two brace-terminated
    /// expression primaries, without invalidating the `};` already written
    /// across the corpus.
    fn at_block_expr_stmt_end(&self, head: SyntaxKind) -> bool {
        matches!(head, SyntaxKind::If | SyntaxKind::Match)
            && self.prev_non_trivia() == SyntaxKind::RBrace
            && !matches!(
                self.current(),
                SyntaxKind::Semicolon | SyntaxKind::RBrace | SyntaxKind::Eof
            )
    }

    fn parse_block_body(&mut self) {
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0036", "expected `}` to close block");
                return;
            }
            if self.try_parse_stmt_keyword() {
                continue;
            }
            // Speculative expression parse. The post-expression token
            // decides whether this was an `ExprStmt` (`;` follows) or
            // the block's trailing-expression slot (`}` follows) — or, for
            // the two brace-terminated primaries, a `BlockExprStmt` that
            // needs neither ([`Self::at_block_expr_stmt_end`]). The
            // checkpoint lets us wrap the prior expression in an
            // `ExprStmt` node only on the statement branches — a trailing
            // expression stays bare under `Block`, preserving the
            // slice-11 CST shape for the common `{ expr }` case.
            let before = self.cursor;
            let head = self.current();
            let cp = self.builder.checkpoint();
            self.parse_expr(0);
            let made_progress = self.cursor > before;
            if made_progress && self.at_block_expr_stmt_end(head) {
                self.builder.start_node_at(cp, SyntaxKind::ExprStmt);
                self.builder.finish_node();
                continue;
            }
            self.eat_trivia();
            if self.at(SyntaxKind::Semicolon) {
                self.builder.start_node_at(cp, SyntaxKind::ExprStmt);
                self.bump(); // consume `;`
                self.builder.finish_node();
                continue;
            }
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.at_eof() {
                if made_progress {
                    self.emit_error_at_cursor("E0036", "expected `}` to close block");
                }
                return;
            }
            // Trailing junk between an expression and the close. Emit
            // one E0036 at the offending position (suppressed when
            // parse_expr made no progress — parse_primary's E0048
            // already named the failure), wrap the run up to (but not
            // including) the matching `}` as an Error region so the
            // outer brace stays a direct child of `Block`, then consume
            // the close.
            if made_progress {
                let span = self.cursor_span();
                self.diagnostics.push(Diagnostic::error(
                    "E0036",
                    "expected `}` to close block",
                    span,
                ));
            }
            self.builder.start_node(SyntaxKind::Error);
            self.skip_to_matching_brace_close();
            self.builder.finish_node();
            if self.at(SyntaxKind::RBrace) {
                self.bump();
            }
            return;
        }
    }

    /// Brace-balanced scan from inside a block. Stops when the cursor sits
    /// on the matching `}` (depth-1 perspective: we entered already one
    /// level deep) or on EOF. Does **not** consume the matching `}` so
    /// the caller can attach it as a direct child of the surrounding
    /// `Block` node.
    fn skip_to_matching_brace_close(&mut self) {
        let mut depth: u32 = 1;
        while !self.at_eof() {
            match self.current() {
                SyntaxKind::LBrace => {
                    depth = depth.saturating_add(1);
                    self.bump();
                }
                SyntaxKind::RBrace => {
                    if depth == 1 {
                        return;
                    }
                    depth -= 1;
                    self.bump();
                }
                _ => self.bump(),
            }
        }
    }
}

/// The three fn-body strategies, classified from the head token after a
/// signature ([`Parser::parse_fn_decl`]): a `{ … }` [`SyntaxKind::Block`], a
/// `= …` equals body (dispatched further into `= intrinsic` vs `= expr` by
/// [`Parser::parse_eq_body`]), or no body at all (an abstract/header
/// declaration). Modeling the dispatch as an enum keeps each `parse_fn_decl`
/// arm a single production call, so new body forms extend the enum rather than
/// growing the dispatch chain.
enum FnBodyForm {
    Block,
    Eq,
    Missing,
}

impl FnBodyForm {
    /// Classify the body form from the parser's current (non-trivia) token.
    fn at(parser: &Parser) -> Self {
        if parser.at(SyntaxKind::LBrace) {
            Self::Block
        } else if parser.at(SyntaxKind::Eq) {
            Self::Eq
        } else {
            Self::Missing
        }
    }
}
