//! Operator declaration production (operators B1, `plan_operators.md` §1).
//!
//! ```text
//! OperatorDecl      ::= operator Fixity Glyph OperatorFieldList
//!                       ParamList ReturnType ExprBody
//! Fixity            ::= infix | prefix | postfix            (contextual Ident)
//! Glyph             ::= <one operator-glyph token>          (`+`, `<<`, `==`, …)
//! OperatorFieldList ::= { ( OperatorField (, OperatorField)* ,? )? }
//! OperatorField     ::= Ident ( : ( IntLit | TypeExpr ) )?
//! ```
//!
//! The grammar is FIXED — headers use no user operators, so parsing
//! `Operators.ck` needs no operator table (nothing circular). This parser only
//! builds the lossless CST; the fixity word, glyph, and `precedence` value are
//! read from the tree + source by the table settle (`operator_table.rs`), which
//! also rejects a forbidden `associativity` field (no associativity —
//! universal, §2). Value-level meaning of the body / `trait:` witness is B2's
//! (resolve) concern.
//!
//! The decl parser lives in its own file so `lib.rs` stays under the R3
//! per-file cap; the fn-signature helpers (`parse_param_list`,
//! `parse_return_type`, `parse_expr_body`) are reused from `fn_decl.rs`.

use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    pub(super) fn parse_operator_decl(&mut self) {
        self.builder.start_node(SyntaxKind::OperatorDecl);
        self.bump(); // consume `operator`
        // Fixity — a contextual identifier (`infix`/`prefix`/`postfix`); the
        // exact word is validated by the settle, which reads its source text.
        self.expect(
            SyntaxKind::Ident,
            "E0138",
            "expected operator fixity (`infix`, `prefix`, or `postfix`) after `operator`",
        );
        // Glyph — exactly one operator-glyph token (`+`, `<<`, `==`, …). Any
        // single token that is not the field-block `{` is taken verbatim; which
        // glyphs are legal operators is the settle's judgment, not the parser's.
        if self.at(SyntaxKind::LBrace) || self.at_eof() {
            self.emit_error_at_cursor(
                "E0139",
                "expected an operator glyph before the `{` field block",
            );
        } else {
            self.bump(); // consume the glyph token
        }
        // `{ precedence: N, trait: T, }` field block.
        if self.at(SyntaxKind::LBrace) {
            self.parse_operator_field_list();
        } else {
            self.emit_error_at_cursor("E0140", "expected `{` to open the operator field block");
        }
        // `(params) -> Ret = body` — reused verbatim from the fn-signature.
        if self.at(SyntaxKind::LParen) {
            self.parse_param_list();
        } else {
            self.emit_error_at_cursor("E0141", "expected `(` to open the operator parameter list");
        }
        if self.at(SyntaxKind::Arrow) {
            self.parse_return_type();
        } else {
            self.emit_error_at_cursor(
                "E0142",
                "expected `->` return type on the operator declaration",
            );
        }
        if self.at(SyntaxKind::Eq) {
            self.parse_expr_body();
        } else {
            self.emit_error_at_cursor("E0143", "expected `= body` on the operator declaration");
        }
        self.builder.finish_node();
    }

    /// `{ ( OperatorField (, OperatorField)* ,? )? }`.
    fn parse_operator_field_list(&mut self) {
        self.builder.start_node(SyntaxKind::OperatorFieldList);
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor(
                    "E0144",
                    "expected `}` to close the operator field block",
                );
                break;
            }
            self.parse_operator_field();
            self.eat_trivia();
            if self.at(SyntaxKind::Comma) {
                self.bump();
            } else if !self.at(SyntaxKind::RBrace) {
                self.emit_error_at_cursor(
                    "E0144",
                    "expected `}` to close the operator field block",
                );
                break;
            }
        }
        self.builder.finish_node();
    }

    /// `Ident ( : ( IntLit | TypeExpr ) )?` — one labeled field. `precedence`
    /// carries an integer, `trait` a trait reference; the value kind is chosen
    /// by the leading token (an `IntLit` is a bare precedence, otherwise a type
    /// path). A bare label with no value round-trips so the settle can reject a
    /// stray `associativity` / `left` / `right` / `none`.
    fn parse_operator_field(&mut self) {
        self.builder.start_node(SyntaxKind::OperatorField);
        // The label is a contextual identifier — `precedence` (a plain `Ident`)
        // or `trait` (the reserved keyword, accepted here as a field label).
        if self.at(SyntaxKind::Ident) || self.at(SyntaxKind::Trait) {
            self.bump();
        } else {
            self.emit_error_at_cursor(
                "E0145",
                "expected an operator field name (`precedence` or `trait`)",
            );
        }
        self.eat_trivia();
        if self.at(SyntaxKind::Colon) {
            self.bump(); // consume `:`
            self.eat_trivia();
            if self.at(SyntaxKind::IntLit) {
                self.bump(); // precedence value
            } else {
                self.parse_type_expr(); // trait reference (`Add<A, B, R>`)
            }
        }
        self.builder.finish_node();
    }
}
