//! Slice-13 productions: the pattern grammar.
//!
//! Grammar (locked in `docs/impl/03-parser.md#pattern-parsing`):
//!
//! ```text
//! Pattern        ::= LiteralPattern | WildcardPattern | ListPattern
//!                  | ConsPattern    | IdentPattern
//!                  (followed by optional `: TypeExpr` -> TypeAssertPattern)
//! ConsPattern    ::= PathExpr ( PatternArgList | FieldPatternList )?
//! PatternArgList ::= ( Pattern (, Pattern)* ,? )
//! FieldPatternList::= { FieldPattern (, FieldPattern)* ,? }
//! FieldPattern   ::= Ident ( : Pattern )? | RestPattern
//! ListPattern    ::= [ ListPatternElem (, ListPatternElem)* ,? ]?
//! ListPatternElem::= Pattern | RestPattern
//! RestPattern    ::= .. Ident?
//! TypeAssertPattern ::= Pattern : TypeExpr        (greedy at top level)
//! ```
//!
//! Disambiguation:
//!
//! - A bare `Ident` followed by `::` (path step or turbofish), `(`, or
//!   `{` parses as a [`ConsPattern`] with a [`PathExpr`] head. Anything
//!   else parses as [`IdentPattern`]; the resolver tells a binding from
//!   a no-payload variant by case + scope.
//! - The `:` separator inside a [`FieldPattern`] is consumed by the
//!   field-pattern production *before* recursing into the value pattern,
//!   so the inner pattern never sees the field's colon. Outside a field,
//!   top-level pattern parsing greedily folds a trailing `: TypeExpr`
//!   into a [`TypeAssertPattern`].
//! - Turbofish (`::<`) in a pattern path is handled by the head's
//!   [`PathExpr`] production — slice 24 lifted the deferral in lockstep
//!   with value-position paths, and the one-token lookahead here matches
//!   [`super::expr`]'s.
//!
//! Slice-12 [`LetStmt`](ck_lex::SyntaxKind::LetStmt) used to carry an
//! optional `: TypeExpr` annotation as a sibling of the binding name.
//! Slice 13 subsumes that slot: the annotation is just a top-level
//! type-asserting pattern. `let x: Int = 5;` now parses as
//! `LetStmt { Let TypeAssertPattern(IdentPattern, :, TypeExpr) = 5 ; }`.
//!
//! The `when` guard suffix listed for slice 13 in `docs/impl/slices.md`
//! lands with [`MatchArm`] in slice 14: there is no production caller
//! in slice 13 (let-bindings cannot carry a guard), so the production
//! would be unreachable. The micro-deviation is documented in
//! `docs/impl/03-parser.md`.
//!
//! Productions live in their own file so `lib.rs` stays under the
//! architectural per-file line cap (R3). The shared cursor / builder /
//! diagnostic helpers on [`crate::Parser`] are reused unchanged.
//!
//! Diagnostic codes introduced by slice 13 (continuing the lexer-shared
//! `E000X` registry — see the table in the crate root docstring and
//! `docs/impl/03-parser.md`):
//!
//! - **E0056** — expected pattern.
//! - **E0057** — expected `]` to close list pattern.
//! - **E0058** — expected `)` to close pattern argument list.
//! - **E0059** — expected `}` to close field pattern list.
//! - **E0060** — expected field name (identifier) or `..` in field
//!   pattern.
//!
//! Slice 13 also broadens **E0053**'s message from
//! "expected binding name (identifier) after `let`" to
//! "expected pattern after `let`" — the slot is the same, but the
//! grammar now accepts any pattern, not just a bare identifier. The
//! diagnostic code itself stays stable per the registry contract.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    /// Parse a pattern at the top level (i.e. *outside* a field-pattern
    /// slot). Greedy: any trailing `: TypeExpr` is folded into a
    /// [`SyntaxKind::TypeAssertPattern`] wrapping the inner pattern.
    ///
    /// Callers that own a slot-specific "expected pattern" diagnostic
    /// (e.g. [`Self::parse_let_stmt`] with E0053) should guard the call
    /// with [`is_pattern_start`] so the generic E0056 from
    /// [`Self::parse_pattern_primary`] doesn't fire alongside the
    /// slot-specific code. Other callers (list elements, pattern arg
    /// list, field pattern value slots) accept the generic E0056 — it
    /// matches the role of the slot.
    pub(super) fn parse_pattern(&mut self) {
        let cp = self.builder.checkpoint();
        let before = self.cursor;
        self.parse_pattern_primary();
        let progressed = self.cursor > before;
        // Top-level type-asserting suffix. We only consume the `:` when
        // the primary actually progressed — otherwise a stray `:` would
        // wrap an empty Error in TypeAssertPattern, which is more
        // confusing than helpful and would shadow the more useful
        // "expected pattern" diagnostic from the primary slot.
        if progressed && self.at(SyntaxKind::Colon) {
            self.builder
                .start_node_at(cp, SyntaxKind::TypeAssertPattern);
            self.bump(); // consume `:`
            self.parse_type_expr();
            self.builder.finish_node();
        }
    }

    /// Parse one pattern primary — i.e. without the trailing
    /// type-assertion suffix. Emits E0056 and an empty `Error` node on
    /// failure so the checkpoint mechanism in [`Self::parse_pattern`]
    /// has a child to wrap (mirrors [`Self::parse_primary`] in
    /// `expr.rs`).
    fn parse_pattern_primary(&mut self) {
        match self.current() {
            SyntaxKind::IntLit
            | SyntaxKind::FloatLit
            | SyntaxKind::StringLit
            | SyntaxKind::CharLit
            | SyntaxKind::TrueKw
            | SyntaxKind::FalseKw => {
                self.builder.start_node(SyntaxKind::LiteralPattern);
                self.bump();
                self.builder.finish_node();
            }
            SyntaxKind::Underscore => {
                self.builder.start_node(SyntaxKind::WildcardPattern);
                self.bump();
                self.builder.finish_node();
            }
            SyntaxKind::LBracket => self.parse_list_pattern(),
            SyntaxKind::Ident => self.parse_ident_or_cons_pattern(),
            _ => {
                let span = self.cursor_span();
                self.diagnostics
                    .push(Diagnostic::error("E0056", "expected pattern", span));
                self.builder.start_node(SyntaxKind::Error);
                self.builder.finish_node();
            }
        }
    }

    /// `Ident` start. Two-token lookahead distinguishes the two outcomes:
    ///
    /// - `Ident ::` (path step or turbofish), `Ident (`, or `Ident {` →
    ///   [`SyntaxKind::ConsPattern`] with a [`SyntaxKind::PathExpr`]
    ///   head. The payload (if any) is the corresponding `*List` node.
    /// - anything else → a bare [`SyntaxKind::IdentPattern`].
    ///
    /// Slice 24 lifted the turbofish guard on the lookahead: `Ident ::<`
    /// now enters [`SyntaxKind::ConsPattern`] (the path carries a
    /// [`SyntaxKind::Turbofish`] tail), matching the parity with
    /// [`Self::parse_path_expr`] called out in
    /// `docs/impl/03-parser.md#path-expressions-vs-turbofish`.
    fn parse_ident_or_cons_pattern(&mut self) {
        let needs_path = self.nth(1) == SyntaxKind::Colon2;
        let has_paren_payload = self.nth(1) == SyntaxKind::LParen;
        let has_brace_payload = self.nth(1) == SyntaxKind::LBrace;

        if !needs_path && !has_paren_payload && !has_brace_payload {
            self.builder.start_node(SyntaxKind::IdentPattern);
            self.bump(); // consume the bare Ident
            self.builder.finish_node();
            return;
        }

        // ConsPattern: PathExpr head plus optional payload. The head is
        // always wrapped in PathExpr even for the single-segment case so
        // payload-bearing and payload-less constructor patterns share
        // one AST accessor (`path()` returns `PathExpr`).
        self.builder.start_node(SyntaxKind::ConsPattern);
        // `false`: a pattern MATCHES a value, it does not produce one, so there
        // is nothing for a `::Name<Args>` coercion tail to coerce. A constructor
        // path keeps the whole `::` chain (`Maybe::None`) and any terminal
        // bare-angle list stays what it was before the coercion tail existed.
        self.parse_path_expr(false);
        match self.current() {
            SyntaxKind::LParen => self.parse_pattern_arg_list(),
            SyntaxKind::LBrace => self.parse_field_pattern_list(),
            _ => {}
        }
        self.builder.finish_node();
    }

    fn parse_list_pattern(&mut self) {
        self.builder.start_node(SyntaxKind::ListPattern);
        self.bump(); // consume `[`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RBracket) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0057", "expected `]` to close list pattern");
                break;
            }
            if self.at(SyntaxKind::DotDot) {
                self.parse_rest_pattern();
            } else {
                self.parse_pattern();
            }
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::RBracket) {
                self.emit_error_at_cursor("E0057", "expected `]` to close list pattern");
                break;
            }
        }
        self.builder.finish_node();
    }

    fn parse_pattern_arg_list(&mut self) {
        self.builder.start_node(SyntaxKind::PatternArgList);
        self.bump(); // consume `(`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RParen) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0058", "expected `)` to close pattern argument list");
                break;
            }
            self.parse_pattern();
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::RParen) {
                self.emit_error_at_cursor("E0058", "expected `)` to close pattern argument list");
                break;
            }
        }
        self.builder.finish_node();
    }

    fn parse_field_pattern_list(&mut self) {
        self.builder.start_node(SyntaxKind::FieldPatternList);
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0059", "expected `}` to close field pattern list");
                break;
            }
            if self.at(SyntaxKind::DotDot) {
                self.parse_rest_pattern();
            } else if self.at(SyntaxKind::Ident) {
                self.parse_field_pattern();
            } else {
                // Stray token inside the field list — mirror the
                // record-body recovery: emit one diagnostic at the
                // offending token, wrap it in an Error node, keep
                // scanning so multi-error recovery works.
                let span = self.cursor_span();
                self.diagnostics.push(Diagnostic::error(
                    "E0060",
                    "expected field name (identifier) or `..` in field pattern",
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
                self.emit_error_at_cursor("E0059", "expected `}` to close field pattern list");
                break;
            }
        }
        self.builder.finish_node();
    }

    fn parse_field_pattern(&mut self) {
        self.builder.start_node(SyntaxKind::FieldPattern);
        self.bump(); // consume field-name Ident (validated by caller)
        if self.at(SyntaxKind::Colon) {
            // Explicit binding: `name: Pattern`. The `:` is the field
            // separator, NOT a type-assertion suffix; the inner pattern
            // parses its own primary and may itself fold a *further*
            // `: TypeExpr` (e.g. `User { name: n: String }`).
            self.bump();
            self.parse_pattern();
        }
        self.builder.finish_node();
    }

    fn parse_rest_pattern(&mut self) {
        self.builder.start_node(SyntaxKind::RestPattern);
        self.bump(); // consume `..`
        // Optional trailing binder. The lexer emits an Ident here as a
        // separate token from `..` (the spread sigil and the binder are
        // two tokens — `..xs` is `DotDot Ident`).
        if self.at(SyntaxKind::Ident) {
            self.bump();
        }
        self.builder.finish_node();
    }
}

/// True iff `kind` can start a pattern. Used by callers (e.g.
/// [`Parser::parse_let_stmt`]) that own a slot-specific "expected
/// pattern" diagnostic — they guard the call with this predicate so the
/// generic E0056 from [`Parser::parse_pattern_primary`] doesn't fire
/// alongside their slot-specific code.
///
/// `Minus` is intentionally absent — negative literal patterns
/// (`-5`) are deferred until a design lands; the same logic that gates
/// unary `-` in [`super::expr`] applies here.
pub(super) const fn is_pattern_start(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Ident
            | SyntaxKind::Underscore
            | SyntaxKind::LBracket
            | SyntaxKind::IntLit
            | SyntaxKind::FloatLit
            | SyntaxKind::StringLit
            | SyntaxKind::CharLit
            | SyntaxKind::TrueKw
            | SyntaxKind::FalseKw
    )
}
