//! Type-expression productions: `parse_type_expr` (with `or`-unions),
//! `parse_type_expr_single`, `parse_type_path`, and `parse_generic_args`.
//!
//! Extracted from `lib.rs` when `or`-union types landed, so the crate
//! root stays under the architectural per-file line cap (R3) as the type
//! grammar grows. These are the productions every type position shares —
//! return types, params, record / data / state fields, generic arguments,
//! `const` annotations, and the `: TypeExpr` suffix of a type-assert
//! pattern — so a focused home keeps the type grammar reviewable in one
//! place and lets `docs/impl/03-parser.md#type-expressions` map to a
//! single file.
//!
//! The methods are `pub(super)` because every declaration module reaches
//! them via `self.parse_type_expr()` / `self.parse_generic_args()` /
//! `self.parse_type_path()`; the visibility mirrors `fn_decl`'s
//! `parse_param_list` / `parse_return_type`. Diagnostic codes (E0019 for a
//! missing type, E0020 for an unterminated generic list) keep the meaning
//! they had in `lib.rs`.

use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    /// Parse a type expression, including `or`-unions
    /// (`Task or TaskErr`, `String or EmptyString`).
    ///
    /// A single type stays a bare [`SyntaxKind::TypeExpr`]; a union of two
    /// or more members is wrapped in a [`SyntaxKind::UnionType`] node via a
    /// checkpoint, so the common single-type case keeps the slice-5 CST
    /// shape unchanged — the same "wrap only when the operator is present"
    /// rule the block loop uses for `ExprStmt` and the Pratt loop for
    /// `BinaryExpr`.
    ///
    /// `or` is the only boolean keyword that produces a type
    /// (docs/syntax.md: *"In type position, only `or` produces a type (a
    /// union); `and` is constraint-only"*), and in every type position a
    /// following `or` can only continue the union — a return type stops at
    /// `effect` / `{`, a param at `,` / `)`, a generic arg at `,` / `>` —
    /// so the fold is greedy and needs no lookahead. A missing member after
    /// `or` reuses E0019 from [`Self::parse_type_expr_single`]; the loop
    /// still terminates because the leading `or` is consumed unconditionally
    /// before the member parse, so the cursor always advances.
    pub(super) fn parse_type_expr(&mut self) {
        let cp = self.builder.checkpoint();
        if !self.parse_type_expr_single() {
            // Non-type at the head: E0019 already emitted, no `TypeExpr`
            // node to fold into a union. Preserve the pre-union behavior
            // (one diagnostic, no wrapper).
            return;
        }
        if self.at(SyntaxKind::Or) {
            self.builder.start_node_at(cp, SyntaxKind::UnionType);
            while self.at(SyntaxKind::Or) {
                self.bump(); // consume `or`
                self.parse_type_expr_single();
            }
            self.builder.finish_node();
        }
    }

    /// Parse one union member: `TypePath GenericArgs?` wrapped in a
    /// [`SyntaxKind::TypeExpr`]. Returns `true` when a `TypeExpr` was
    /// produced and `false` (after emitting E0019) when the cursor was not
    /// on a type head — the `bool` lets [`Self::parse_type_expr`] decide
    /// whether there is anything to fold into a union.
    ///
    /// A bounded collection carries its maximum size as an ordinary
    /// type-level argument inside the generic list — `List<Int, 12>`,
    /// `Map<String, Int, 100>`, `String<256>` (see
    /// [types.md · Collections carry a maximum size](../../../../docs/types.md#collections-carry-a-maximum-size)).
    /// The size is the `size` named lowercase parameter filled positionally
    /// like any other generic argument (an `IntLit`), parsed by
    /// [`Self::parse_generic_args`]; there is no separate bound syntax. The
    /// rule that a *collection* type must carry a size (and a non-collection
    /// cannot) is a type-system concern (`E07xx`), not the parser's.
    pub(super) fn parse_type_expr_single(&mut self) -> bool {
        self.eat_trivia();
        // A bare `_` is the standalone wildcard type — its one meaningful home
        // is the `trap(e: _)` binder, where the type stage reads it as the
        // closed `Error` existential. It parses as a distinct
        // [`SyntaxKind::WildcardType`] leaf (no `TypePath`), so the lift can tell
        // it apart from a malformed type and from the `_` inside a `GenericArgs`
        // slot. Anywhere but a trap binder it is not a manifest type and the
        // lift fail-softs it to `Unknown` (docs/impl/type-system/TY8…).
        if self.at(SyntaxKind::Underscore) {
            self.builder.start_node(SyntaxKind::WildcardType);
            self.bump(); // consume `_`
            self.builder.finish_node();
            return true;
        }
        // The structural `Tuple` type `(| T, U |)` / `(| a: T, b: U |)`. A
        // distinct head token (`(|`), so it dispatches like `_` above and folds
        // into an `or`-union for free (it returns `true`).
        if self.at(SyntaxKind::LParenPipe) {
            self.parse_tuple_type();
            return true;
        }
        if !self.at(SyntaxKind::Ident) {
            self.emit_error_at_cursor("E0019", "expected type");
            return false;
        }
        self.builder.start_node(SyntaxKind::TypeExpr);
        self.parse_type_path();
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_args();
        }
        self.builder.finish_node();
        true
    }

    /// Parse a `Tuple` type `(| T, U |)` / `(| a: T, b: U |)`. Caller asserts
    /// the cursor is at `(|`. Each component is an optional `Ident :` label
    /// (see [`Self::parse_tuple_component_label`]) followed by a type
    /// expression; a trailing comma is allowed. Identity is structural, by the
    /// ordered component types; a missing `|)` is **E0130**.
    pub(super) fn parse_tuple_type(&mut self) {
        self.builder.start_node(SyntaxKind::TupleType);
        self.bump(); // consume `(|`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::PipeRParen) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0130", "expected `|)` to close tuple type");
                break;
            }
            self.parse_tuple_component_label();
            self.parse_type_expr();
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::PipeRParen) {
                self.emit_error_at_cursor("E0130", "expected `|)` to close tuple type");
                break;
            }
        }
        self.builder.finish_node();
    }

    /// Consume an optional tuple-component label `Ident :` — a single `Ident`
    /// followed by a single `Colon` (never `::`, which is `Colon2`). Both
    /// tokens are bumped into the active node; a positional component (no
    /// `Ident :`) leaves the cursor untouched. Shared by [`Self::parse_tuple_type`]
    /// and the tuple-literal production (`expr.rs`).
    pub(super) fn parse_tuple_component_label(&mut self) {
        if self.at(SyntaxKind::Ident) && self.nth(1) == SyntaxKind::Colon {
            self.bump(); // label identifier
            self.bump(); // `:`
        }
    }

    pub(super) fn parse_type_path(&mut self) {
        // `Ident (:: Ident)*` per docs/syntax.md. The caller has
        // already verified the leading Ident.
        self.builder.start_node(SyntaxKind::TypePath);
        self.bump(); // consume leading Ident
        loop {
            if !self.at(SyntaxKind::Colon2) {
                break;
            }
            self.bump(); // consume `::`
            if !self.expect(SyntaxKind::Ident, "E0019", "expected type") {
                break;
            }
        }
        self.builder.finish_node();
    }

    pub(super) fn parse_generic_args(&mut self) {
        self.builder.start_node(SyntaxKind::GenericArgs);
        self.bump(); // consume `<`
        loop {
            self.eat_trivia();
            if self.at_close_angle() {
                self.bump_close_angle();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0020", "expected `>` to close generic list");
                break;
            }
            // A generic argument is either a type expression or a
            // **type-level value / wildcard**: an integer literal
            // (`String<12>`, `List<Int, 8>`), a string literal
            // (`Role<"Admin">`), or `_` (`Sized<_, _>`, an inferred slot).
            // These are bumped as bare tokens under `GenericArgs` — they
            // round-trip losslessly and the type-arg readers skip
            // non-`TypeRef` children. The const-generic semantics are a
            // type-system concern (docs/types.md, open-questions #25).
            if matches!(
                self.current(),
                SyntaxKind::IntLit | SyntaxKind::StringLit | SyntaxKind::Underscore
            ) {
                self.bump();
            } else {
                self.parse_type_expr();
            }
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at_close_angle() {
                self.emit_error_at_cursor("E0020", "expected `>` to close generic list");
                break;
            }
        }
        self.builder.finish_node();
    }
}
