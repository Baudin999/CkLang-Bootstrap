//! Slice-7 productions: `fn` declaration.
//!
//! The grammar (locked in `docs/syntax.md#function-declaration-rules`) is
//!
//! ```text
//! fn Name <Generics>? ( Params ) ReturnType? EffectClause? Block
//! ```
//!
//! where `Block` is the function body. In slice 7 the body's contents are
//! consumed via brace-balance and held under a [`SyntaxKind::Block`] node
//! without further structure; the expression-parser slice fills it in.
//!
//! Productions live in their own file so `lib.rs` stays under the
//! architectural per-file line cap (R3). The shared cursor / builder /
//! diagnostic helpers on [`crate::Parser`] are reused unchanged: this
//! module only adds `parse_fn_decl` and its private helpers.
//!
//! Diagnostic codes introduced by this slice: see the table in the crate
//! root docstring and `docs/impl/03-parser.md`.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    pub(super) fn parse_fn_decl(&mut self) {
        self.builder.start_node(SyntaxKind::FnDecl);
        self.bump(); // consume `fn`
        self.expect(
            SyntaxKind::Ident,
            "E0029",
            "expected function name (identifier) after `fn`",
        );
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
        if self.at(SyntaxKind::LBrace) {
            self.parse_block();
        } else {
            self.emit_error_at_cursor("E0035", "expected `{` to open function body");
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

    fn parse_block(&mut self) {
        // Slice-7 placeholder: brace-balanced scan of the body. Every token
        // between the opening `{` and its matching `}` lands under the
        // Block node so the CST remains byte-complete and downstream
        // stages can locate the body region. Slice 8 replaces this with
        // statement + trailing-expression parsing per docs/syntax.md.
        self.builder.start_node(SyntaxKind::Block);
        self.bump(); // consume `{`
        let mut depth: u32 = 1;
        while !self.at_eof() {
            match self.current() {
                SyntaxKind::LBrace => {
                    depth = depth.saturating_add(1);
                    self.bump();
                }
                SyntaxKind::RBrace => {
                    depth -= 1;
                    self.bump();
                    if depth == 0 {
                        self.builder.finish_node();
                        return;
                    }
                }
                _ => self.bump(),
            }
        }
        // EOF reached before depth returned to zero.
        self.emit_error_at_cursor("E0036", "expected `}` to close function body");
        self.builder.finish_node();
    }
}
