//! Slice-26 productions: `effect` declaration + operation signatures.
//!
//! The grammar (locked in `docs/effects.md#effect-declarations`) is
//!
//! ```text
//! effect Name <Generics>? { EffectOp* }
//! EffectOp = fn Name <Generics>? ( Params ) ReturnType? EffectClause?
//! ```
//!
//! An effect body holds operation *signatures* and the bundled `test { }`
//! mock block. Operation signatures have no bodies — those live in
//! providers (`mod X provides Effect`, a later slice) and in the test
//! block. The `test { }` block landed as a real production in slice 27
//! (`test_decl.rs`); the effect-body loop dispatches `test` to it. A
//! stray brace-delimited region with no leading keyword still recovers
//! the way `trait_decl.rs` recovers over a stray inner block: the
//! brace-balanced region becomes one `Error` node so the effect-body
//! loop never mistakes the block's `}` for its own close.
//!
//! An effect operation is structurally a [`SyntaxKind::TraitMethod`]
//! minus nothing — same `fn` signature shape — so the param-list /
//! return-type / effect-clause helpers from `fn_decl.rs` are reused
//! verbatim (E0030..E0034 carry the same meaning). The operation gets
//! its own [`SyntaxKind::EffectOp`] node kind rather than reusing
//! `TraitMethod` because the AST projection wants `operations()`
//! separate from a trait's `methods()`, and the grammatical context
//! should stay greppable.
//!
//! Productions live in their own file so `lib.rs` stays under the
//! architectural per-file line cap (R3).
//!
//! Diagnostic codes introduced by this slice (E0087..E0091): see the
//! canonical table in `docs/impl/03-parser.md#diagnostic-codes`.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    pub(super) fn parse_effect_decl(&mut self) {
        self.builder.start_node(SyntaxKind::EffectDecl);
        self.bump(); // consume `effect`
        self.expect(
            SyntaxKind::Ident,
            "E0087",
            "expected effect name (identifier) after `effect`",
        );
        // `effect Alloc<Ctx>` — marker effects parameterise the name.
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_params();
        }
        if self.at(SyntaxKind::LBrace) {
            self.parse_effect_body();
        } else {
            self.emit_error_at_cursor("E0088", "expected `{` after effect header");
        }
        self.builder.finish_node();
    }

    fn parse_effect_body(&mut self) {
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at_eof() {
                self.emit_error_at_cursor("E0089", "expected `}` to close effect body");
                return;
            }
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.at(SyntaxKind::Fn) {
                self.parse_effect_op();
                continue;
            }
            if self.at(SyntaxKind::Test) {
                // The bundled `test { }` mock block — a real production
                // since slice 27 (it brace-balanced as an Error region in
                // slice 26). An effect body may hold at most one, but the
                // one-block rule is semantic; the parser accepts the shape.
                self.parse_test_block();
                continue;
            }
            if self.at(SyntaxKind::LBrace) {
                // Stray brace-delimited region with no leading keyword.
                // Brace-balance through it as one Error region so the
                // effect-body loop doesn't mistake the inner `}` for its
                // own close (same recovery `trait_decl.rs` uses for a
                // stray method body).
                self.emit_error_at_cursor("E0090", "expected `fn`, `test`, or `}` in effect body");
                self.builder.start_node(SyntaxKind::Error);
                self.skip_brace_balanced();
                self.builder.finish_node();
                continue;
            }
            // Any other stray token — mirror the trait-body recovery: emit
            // one diagnostic at the offending token, wrap it in an Error
            // node, keep scanning so multi-error recovery works.
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0090",
                "expected `fn`, `test`, or `}` in effect body",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
    }

    fn parse_effect_op(&mut self) {
        self.builder.start_node(SyntaxKind::EffectOp);
        self.bump(); // consume `fn`
        self.expect(
            SyntaxKind::Ident,
            "E0091",
            "expected effect operation name (identifier) after `fn`",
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
        // No Block: an effect operation is a signature only. The next
        // token should be `fn` (next op) or `}` (end of the effect body);
        // both are handled by the surrounding body loop.
        self.builder.finish_node();
    }
}
