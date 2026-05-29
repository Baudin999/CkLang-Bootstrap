//! Slice-8 productions: `trait` declaration.
//!
//! The grammar (locked in `docs/traits.md`) is
//!
//! ```text
//! trait Name <Generics>? { TraitMethod* }
//! TraitMethod = fn Name <Generics>? ( Params ) ReturnType? EffectClause?
//! ```
//!
//! A trait body holds only method signatures — no default bodies, no
//! associated types, no associated constants. The trait-method node
//! intentionally does *not* carry a [`SyntaxKind::Block`] child; the
//! body absence is part of the grammar, not a parse error.
//!
//! Productions live in their own file (alongside `fn_decl.rs`) so
//! `lib.rs` stays under the architectural per-file line cap (R3). The
//! param-list / return-type / effect-clause helpers are shared with
//! `fn_decl`: a trait method's signature is structurally a `FnDecl`
//! minus the body, so re-implementing the same productions would split
//! the grammatical contract across two files. The diagnostic codes
//! (E0030..E0034) carry the same meaning in both callers because the
//! slot semantics are identical.
//!
//! Diagnostic codes introduced by this slice (E0037..E0041): see the
//! table in the crate root docstring and `docs/impl/03-parser.md`.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    pub(super) fn parse_trait_decl(&mut self) {
        self.builder.start_node(SyntaxKind::TraitDecl);
        self.bump(); // consume `trait`
        self.expect(
            SyntaxKind::Ident,
            "E0037",
            "expected trait name (identifier) after `trait`",
        );
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_params();
        }
        // A trait may compose other traits (Q4 lock 2026-05-29,
        // docs/types.md): `trait Collection<T, size: Size> composes
        // Sized<T, size>` makes every Collection also Sized. `composes`
        // mixes in **traits only** — the same clause records and data use,
        // reused verbatim (each composed trait may carry generic args).
        if self.at(SyntaxKind::Composes) {
            self.parse_composes_clause();
        }
        if self.at(SyntaxKind::LBrace) {
            self.parse_trait_body();
        } else {
            self.emit_error_at_cursor("E0038", "expected `{` after trait header");
        }
        self.builder.finish_node();
    }

    fn parse_trait_body(&mut self) {
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at_eof() {
                self.emit_error_at_cursor("E0039", "expected `}` to close trait body");
                return;
            }
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.at(SyntaxKind::Fn) {
                self.parse_trait_method();
                continue;
            }
            if self.at(SyntaxKind::LBrace) {
                // Stray inner block — almost certainly a user who wrote a
                // method *body* inside a trait. Brace-balance through it
                // as one Error region so the trait body loop doesn't
                // mistake the matching `}` for its own close. Without
                // this, a single misplaced `{}` would cascade into an
                // E0039 ("unterminated trait body") for the wrong reason.
                self.emit_error_at_cursor("E0040", "expected `fn` to start a trait method, or `}`");
                self.builder.start_node(SyntaxKind::Error);
                self.skip_brace_balanced();
                self.builder.finish_node();
                continue;
            }
            // Any other stray token — mirror the record-body / data-body
            // recovery: emit one diagnostic at the offending token, wrap
            // it in an Error node, keep scanning so multi-error recovery
            // works.
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0040",
                "expected `fn` to start a trait method, or `}`",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
    }

    fn parse_trait_method(&mut self) {
        self.builder.start_node(SyntaxKind::TraitMethod);
        self.bump(); // consume `fn`
        self.expect(
            SyntaxKind::Ident,
            "E0041",
            "expected trait method name (identifier) after `fn`",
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
        // No Block: a trait method is a signature only. The next token
        // should be `fn` (start of the next method) or `}` (end of the
        // trait body); both are handled by the surrounding body loop.
        self.builder.finish_node();
    }

    pub(super) fn skip_brace_balanced(&mut self) {
        // Assumes the cursor sits on a `{`. Consumes through the matching
        // `}` (or EOF), pushing every token into the active builder
        // frame so the CST remains byte-complete across the recovered
        // region. Used by `parse_trait_body` when a stray block appears
        // where a trait method's `fn` keyword was expected, and by
        // `effect_decl.rs` to skip the slice-27 `test { }` mock block
        // until it is parsed for real. `pub(super)` so the sibling module
        // reuses one brace-balanced recovery instead of re-implementing it.
        self.bump(); // consume opening `{`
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
                        return;
                    }
                }
                _ => self.bump(),
            }
        }
    }
}
