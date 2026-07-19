//! Slice-8 productions: `trait` declaration.
//!
//! The grammar (locked in `docs/traits.md`) is
//!
//! ```text
//! trait Name <Generics>? <Composes>? { (TraitMethod | RecordField)* }
//! TraitMethod = fn Name <Generics>? ( Params ) ReturnType? EffectClause?
//! ```
//!
//! A trait body holds method signatures **and** field declarations — the
//! Scala-trait / Swift-protocol-property style (`docs/traits.md#trait-fields`):
//! a body field `id: u64` contributes a same-named field to every value of an
//! implementing type. Fields and methods interleave freely. A field is one
//! `name: TypeExpr` slot, parsed by the **shared** [`SyntaxKind::RecordField`]
//! production (`parse_record_field`) — the same node a `record` body and a
//! named-variant payload use — so every consumer walks fields with one CST
//! projection. An optional `= default` on a field is deferred with the
//! record-field default. No default method bodies, associated types, or
//! associated constants. The trait-method node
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
            if self.at(SyntaxKind::Const) {
                // A trait const member (`const markers: List<Marker, 4>`) — a
                // required compile-time slot with a mandatory type and NO
                // initializer, the compile-time sibling of a trait field
                // (`plan_literals` §2). An implementing type supplies the value in
                // its `impl` via an `ImplConst`.
                self.parse_trait_const();
                continue;
            }
            if self.at(SyntaxKind::Ident) {
                // A body field (`id: u64`). Reuse the record-field production
                // verbatim so a trait field, a record field, and a named-variant
                // payload field all project as one `RecordField` node
                // (`docs/traits.md#trait-fields`). The leading `Ident` is the
                // field name, validated here exactly as `parse_record_body` does.
                self.parse_record_field();
                continue;
            }
            if self.at(SyntaxKind::LBrace) {
                // Stray inner block — almost certainly a user who wrote a
                // method *body* inside a trait. Brace-balance through it
                // as one Error region so the trait body loop doesn't
                // mistake the matching `}` for its own close. Without
                // this, a single misplaced `{}` would cascade into an
                // E0039 ("unterminated trait body") for the wrong reason.
                self.emit_error_at_cursor("E0040", "expected `fn`, `const`, a field name, or `}`");
                self.builder.start_node(SyntaxKind::Error);
                self.skip_brace_balanced();
                self.builder.finish_node();
                continue;
            }
            // Any other stray token — emit ONE diagnostic for the whole
            // run (mirrors the impl-body fix for debt #10 / gap G5: a
            // token-at-a-time recovery cascades a single bad member into
            // one diagnostic per remaining token), then skip to the next
            // `fn` / field-name `Ident` / `}` boundary as one Error node
            // so the trait body loop resyncs there. The CST stays
            // byte-complete: every skipped token lands inside the Error
            // node.
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0040",
                "expected `fn`, `const`, a field name, or `}`",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            while !self.at_eof()
                && !self.at(SyntaxKind::Fn)
                && !self.at(SyntaxKind::Const)
                && !self.at(SyntaxKind::Ident)
                && !self.at(SyntaxKind::RBrace)
            {
                self.bump();
            }
            self.builder.finish_node();
        }
    }

    /// `const Name : TypeExpr` — a trait const member (`plan_literals` §2): a
    /// required compile-time slot with a **mandatory** type and **no**
    /// initializer or `;`, the compile-time sibling of a trait field. The value
    /// is supplied per implementing type by an `impl` `ImplConst`. Reuses the
    /// const-decl diagnostic codes (E0083 name, E0084 `:`) — the grammatical
    /// roles are identical, so their stable messages carry over. A trailing
    /// `= expr` (a value on a required slot) is NOT consumed here — it falls to
    /// the trait-body loop as a stray token (E0040), the negative that keeps a
    /// trait const a signature, not a definition.
    fn parse_trait_const(&mut self) {
        self.builder.start_node(SyntaxKind::TraitConst);
        self.bump(); // consume `const`
        self.expect(
            SyntaxKind::Ident,
            "E0083",
            "expected constant name (identifier) after `const`",
        );
        if self.expect(
            SyntaxKind::Colon,
            "E0084",
            "expected `:` after constant name",
        ) {
            self.parse_type_expr();
        }
        self.builder.finish_node();
    }

    fn parse_trait_method(&mut self) {
        self.builder.start_node(SyntaxKind::TraitMethod);
        self.bump(); // consume `fn`
        // Name slot: an ordinary identifier, or a contextual-name keyword
        // (`not`) accepted as an identifier here (owner 2026-07-18) — so a
        // trait declaration can spell `fn not(a: T) -> T`, e.g. `trait Not<T>`.
        self.expect_name(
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
