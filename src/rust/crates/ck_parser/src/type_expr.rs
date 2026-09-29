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
    /// types.md · Collections carry a maximum size).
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
        // The function type `Fn(T, U) -> R` — a distinct head token, so it
        // dispatches like the tuple type above and folds into an `or`-union
        // for free.
        if self.at(SyntaxKind::FnTypeKw) {
            self.parse_fn_type();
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

    /// Parse a function type `Fn(T, U) -> R` into a [`SyntaxKind::FnType`]
    /// node: the parameter types in order, then the return type.
    ///
    /// The `-> R` is MANDATORY (E0019 without it), so the child list is
    /// unambiguous — the last child is always the return type. A function type
    /// is a compile-time-only type with no runtime representation
    /// (`ck_types::arena_size` calls the lifted `Ty::Fn` opaque/unsizable), so
    /// it may be named at a boundary and never stored.
    ///
    /// Caller asserts the cursor is on [`SyntaxKind::FnTypeKw`].
    fn parse_fn_type(&mut self) {
        self.builder.start_node(SyntaxKind::FnType);
        self.bump(); // consume `Fn`
        if !self.expect(SyntaxKind::LParen, "E0019", "expected `(` after `Fn`") {
            self.builder.finish_node();
            return;
        }
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RParen) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0019", "expected `)` to close function type");
                break;
            }
            if !self.parse_type_expr_single() {
                break;
            }
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::RParen) {
                self.emit_error_at_cursor("E0019", "expected `)` to close function type");
                break;
            }
        }
        self.eat_trivia();
        if self.at(SyntaxKind::Arrow) {
            self.bump(); // consume `->`
            self.parse_type_expr_single();
        } else {
            self.emit_error_at_cursor("E0019", "expected `->` and a return type");
        }
        self.builder.finish_node();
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
            if self.at_generic_value_expr() {
                self.parse_generic_value_expr(0, 0);
            } else if matches!(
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

    /// Whether the current generic-argument slot opens a **type-level value
    /// expression** (`sa + sb`, `2 * n`, `(sa + sb)`) rather than a type or a
    /// bare literal. True iff the leading atom is a value atom (`(`, or an
    /// `Ident` / `IntLit` immediately followed by a **value-infix glyph**). A
    /// lone `Ident` (`String<sa>`, a param ref or a type ref — the lift decides
    /// by parameter kind) and a lone `IntLit` (`List<Int, 12>`) are NOT value
    /// expressions, so their existing shapes are preserved.
    fn at_generic_value_expr(&self) -> bool {
        match self.current() {
            // A parenthesised value expression — `(` is never a type head, so
            // there is no ambiguity with a type slot.
            SyntaxKind::LParen => true,
            // `a.size`: an earlier parameter's bound (chapter 5, "A type may
            // name an earlier parameter"). `.` is never a type glyph, so this
            // is no ambiguity either.
            SyntaxKind::Ident if self.nth(1) == SyntaxKind::Dot => true,
            // `Project::measured.myfile`: a qualified const record's field.
            SyntaxKind::Ident
                if self.nth(1) == SyntaxKind::Colon2
                    && self.nth(2) == SyntaxKind::Ident
                    && self.nth(3) == SyntaxKind::Dot =>
            {
                true
            }
            SyntaxKind::Ident | SyntaxKind::IntLit => self.is_value_infix_glyph(self.nth(1)),
            _ => false,
        }
    }

    /// Whether `glyph` may act as a **value-infix operator inside a generic
    /// argument**. Content-driven: any glyph the operator table declares infix,
    /// *except* the angle family (`<`, `>`, `<<`, `>>`) which is reserved to
    /// delimit / close the generic list (`String<a > b>` is `String<a>` closed,
    /// never a comparison). Precedence itself still comes from the table; only
    /// this structural exclusion is the parser's — mirroring [`at_close_angle`].
    fn is_value_infix_glyph(&self, glyph: SyntaxKind) -> bool {
        !matches!(
            glyph,
            SyntaxKind::LAngle
                | SyntaxKind::RAngle
                | SyntaxKind::LAngleAngle
                | SyntaxKind::RAngleAngle
        ) && self.operators.infix_prec(glyph).is_some()
    }

    /// Parse one type-level value expression into a [`SyntaxKind::GenericValueExpr`]
    /// tree via precedence climbing over the value-infix glyphs. `depth` bounds
    /// parenthesis nesting (bounded-everything discipline); over the cap emits
    /// **E0147** and stops. The tree nests each binary application under its own
    /// `GenericValueExpr`, so a later stage walks it structurally with no need
    /// for the operator precedence table.
    fn parse_generic_value_expr(&mut self, min_bp: u8, depth: u16) {
        let cp = self.builder.checkpoint();
        self.parse_generic_value_atom(depth);
        loop {
            self.eat_trivia();
            let op = self.current();
            if !self.is_value_infix_glyph(op) {
                break;
            }
            let Some(prec) = self.operators.infix_prec(op) else {
                break;
            };
            let bp = crate::expr::op_bp(prec);
            if bp < min_bp {
                break;
            }
            self.builder.start_node_at(cp, SyntaxKind::GenericValueExpr);
            self.bump(); // consume the value-infix glyph
            self.parse_generic_value_expr(bp + 1, depth);
            self.builder.finish_node();
        }
    }

    /// Parse one value-expression atom into the active frame: a bare `Ident`
    /// (a value-parameter reference), a projection `Ident . Ident` (an earlier
    /// parameter's bound), an `IntLit` (a literal), or a parenthesised
    /// sub-expression `( … )`. `depth` bounds parenthesis nesting; over the cap
    /// (16) emits **E0147**. A non-atom emits **E0019** so the checkpoint always
    /// wraps something.
    fn parse_generic_value_atom(&mut self, depth: u16) {
        self.eat_trivia();
        match self.current() {
            SyntaxKind::Ident | SyntaxKind::IntLit => {
                // A lone atom slot is still wrapped in a `GenericValueExpr` (via
                // the caller's checkpoint) only when an operator follows; here we
                // wrap the atom in its own node so a nested operand is a uniform
                // `GenericValueExpr` child, not a bare token the walker must
                // special-case.
                self.builder.start_node(SyntaxKind::GenericValueExpr);
                let ident = self.at(SyntaxKind::Ident);
                self.bump();
                // `Module::name.field`: the qualifier stays inside the atom.
                if ident && self.at(SyntaxKind::Colon2) && self.nth(1) == SyntaxKind::Ident {
                    self.bump(); // `::`
                    self.bump(); // name
                }
                // A projection `a.size` stays one atom, `Ident Dot Ident`, so
                // `a.size + 1` nests it like any other operand.
                if ident && self.at(SyntaxKind::Dot) {
                    self.bump(); // `.`
                    self.expect(
                        SyntaxKind::Ident,
                        "E0019",
                        "expected a field name after `.`",
                    );
                }
                self.builder.finish_node();
            }
            SyntaxKind::LParen => {
                if depth >= GENERIC_VALUE_EXPR_MAX_DEPTH {
                    self.emit_error_at_cursor(
                        "E0147",
                        "type-level value expression nests too deeply (max 16)",
                    );
                    return;
                }
                self.builder.start_node(SyntaxKind::GenericValueExpr);
                self.bump(); // consume `(`
                self.parse_generic_value_expr(0, depth + 1);
                self.eat_trivia();
                self.expect(
                    SyntaxKind::RParen,
                    "E0147",
                    "expected `)` to close value expression",
                );
                self.builder.finish_node();
            }
            _ => {
                self.emit_error_at_cursor("E0019", "expected a value expression");
            }
        }
    }
}

/// Maximum parenthesis-nesting depth of a type-level value expression — the
/// bounded-everything cap (over it → E0147). Sixteen is well beyond any
/// realistic size-arithmetic expression.
const GENERIC_VALUE_EXPR_MAX_DEPTH: u16 = 16;
