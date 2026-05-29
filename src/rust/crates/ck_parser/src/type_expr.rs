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

    /// Parse one union member: `TypePath GenericArgs? SizeBound?` wrapped
    /// in a [`SyntaxKind::TypeExpr`]. Returns `true` when a `TypeExpr` was
    /// produced and `false` (after emitting E0019) when the cursor was not
    /// on a type head — the `bool` lets [`Self::parse_type_expr`] decide
    /// whether there is anything to fold into a union.
    ///
    /// The trailing `( IntLit )` slot is the **size bound** from
    /// [types.md · Collections carry a maximum size](../../../../docs/types.md#collections-carry-a-maximum-size)
    /// (locked 2026-05-28): `List<Int>(12)`, `String(256)`, `Map<K, V>(N)`,
    /// `Buffer<u8>(4096)`. The bound is part of the type's identity.
    ///
    /// The parser accepts the bound on **any** type reference, even ones the
    /// type system will later say cannot carry one — every type position
    /// terminates on a token that can only be a bound's `(` (a record field
    /// closes on `,` / `}`; a param on `,` / `)`; a return type on `{` /
    /// `effect` / `or`; a generic arg on `,` / `>`; a `const` annotation on
    /// `=`; a `catch` binder on `)`). So a `(` here is unambiguous and the
    /// fold is greedy without lookahead. The rule that a *collection* type
    /// must carry a bound (and a non-collection cannot) is a type-system
    /// concern (`E07xx`), not the parser's.
    pub(super) fn parse_type_expr_single(&mut self) -> bool {
        self.eat_trivia();
        if !self.at(SyntaxKind::Ident) {
            self.emit_error_at_cursor("E0019", "expected type");
            return false;
        }
        self.builder.start_node(SyntaxKind::TypeExpr);
        self.parse_type_path();
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_args();
        }
        if self.at(SyntaxKind::LParen) {
            self.parse_size_bound();
        }
        self.builder.finish_node();
        true
    }

    /// Parse a `( IntLit )` size-bound suffix into a
    /// [`SyntaxKind::SizeBound`] node. The caller has already verified the
    /// leading `(`.
    ///
    /// Today the slot accepts a single integer literal only — per
    /// [types.md](../../../../docs/types.md#collections-carry-a-maximum-size):
    /// *"the compiler accepts only literal size arguments today"*. A
    /// non-literal slot (`List<Int>(N)`, `List<Int>(N+M)`) emits **E0113**
    /// and recovers by accepting the next token as the bound's contents so
    /// the surrounding production keeps going; a missing close paren emits
    /// **E0114**. `const`-parameterised sizes ([open-questions #25](../../../../docs/open-questions.md))
    /// and size arithmetic are deferred.
    fn parse_size_bound(&mut self) {
        self.builder.start_node(SyntaxKind::SizeBound);
        self.bump(); // consume `(`
        self.eat_trivia();
        if self.at(SyntaxKind::IntLit) {
            self.bump();
        } else if !self.at(SyntaxKind::RParen) {
            // Non-literal token at the bound slot — emit E0113 and consume
            // the offending token as an Error node so the close-paren
            // recovery still has a chance to fire on the same `)`.
            self.emit_error_at_cursor("E0113", "expected integer literal in size bound");
            if !self.at_eof() {
                self.builder.start_node(SyntaxKind::Error);
                self.bump();
                self.builder.finish_node();
            }
        } else {
            // Empty `()` — emit E0113, fall through to the close-paren expect.
            self.emit_error_at_cursor("E0113", "expected integer literal in size bound");
        }
        self.eat_trivia();
        if self.at(SyntaxKind::RParen) {
            self.bump();
        } else {
            self.emit_error_at_cursor("E0114", "expected `)` to close size bound");
        }
        self.builder.finish_node();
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
            if self.at(SyntaxKind::RAngle) {
                self.bump();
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
            } else if !self.at(SyntaxKind::RAngle) {
                self.emit_error_at_cursor("E0020", "expected `>` to close generic list");
                break;
            }
        }
        self.builder.finish_node();
    }
}
