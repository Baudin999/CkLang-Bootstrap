//! Slice-9 productions: `impl` declaration.
//!
//! The grammar (locked in `docs/traits.md#implementation`, todo #4
//! locked 2026-05-21) is
//!
//! ```text
//! impl <Binders>? TypePath <TypeArgs> { FnDecl* }
//! ```
//!
//! The optional binder list is the same `<…>` production every declaration
//! uses (`parse_generic_params`): `impl<T> Collection<List<T, n>, T>` binds `T`
//! for the head and every method inside it (R10, `redesign_lists.md`). A size
//! is still bound by appearance in the head, as `n` is here.
//!
//! Every impl uses the unified `<TypeArgs>` form. There is no `on`
//! form and no privileged `self` — single-parameter and multi-parameter
//! impls share one grammar rule, every method parameter is explicit,
//! and the impl body's method signatures mirror the trait's signatures
//! with type parameters substituted for concrete types.
//!
//! Impl-body methods are full [`SyntaxKind::FnDecl`] nodes — an impl
//! method is structurally identical to a free function (signature plus
//! a block-balanced body). The resolver distinguishes "impl method"
//! from "free function" by walking up to the enclosing node; the
//! parser does not need a separate `ImplMethod` kind.
//!
//! Productions live in their own file (alongside `fn_decl.rs` and
//! `trait_decl.rs`) so `lib.rs` stays under the architectural per-file
//! line cap (R3). `parse_type_path` and `parse_generic_args` are
//! reused from `lib.rs` (sibling-module access to the parent's private
//! `impl Parser` items), and `parse_fn_decl` is reused from
//! `fn_decl.rs`.
//!
//! Diagnostic codes introduced by this slice (E0042..E0046): see the
//! table in the crate root docstring and `docs/impl/03-parser.md`.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    pub(super) fn parse_impl_decl(&mut self) {
        self.builder.start_node(SyntaxKind::ImplDecl);
        self.bump(); // consume `impl`
        self.eat_trivia();
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_params();
            self.eat_trivia();
        }
        if self.at(SyntaxKind::Ident) {
            // The trait reference is `Ident (:: Ident)*`. We use a bare
            // `TypePath` (not a wrapping `TypeExpr`) because the trait
            // name is semantically distinct from a type expression — it
            // names *the trait being implemented*, and its generic-args
            // list lives at the `ImplDecl` level, not nested inside a
            // `TypeExpr`. Keeping these as direct siblings of `ImplDecl`
            // mirrors the locked grammar shape one-for-one.
            self.parse_type_path();
            // The `<TypeArgs>` clause is required by the locked design (todo
            // #4). Bare `impl Show { ... }` is a parse error — there is no
            // type-argument-less impl form because a trait without type
            // parameters cannot constrain anything (see `docs/traits.md`).
            if self.at(SyntaxKind::LAngle) {
                self.parse_generic_args();
            } else {
                self.emit_error_at_cursor(
                    "E0043",
                    "expected `<...>` type arguments after impl trait name",
                );
            }
        } else {
            // A missing trait name is the one error: the arguments it would
            // have taken are not asked for as well.
            self.emit_error_at_cursor("E0042", "expected trait name (identifier) after `impl`");
            if self.at(SyntaxKind::LAngle) {
                self.parse_generic_args();
            }
        }
        if self.at(SyntaxKind::LBrace) {
            self.parse_impl_body();
        } else {
            self.emit_error_at_cursor("E0044", "expected `{` after impl header");
        }
        self.builder.finish_node();
    }

    fn parse_impl_body(&mut self) {
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at_eof() {
                self.emit_error_at_cursor("E0045", "expected `}` to close impl body");
                return;
            }
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                return;
            }
            if self.at(SyntaxKind::Fn) {
                // An impl method is a full `FnDecl` — same productions
                // as a top-level free function, body and all. The body's
                // brace-balance is handled inside `parse_block`, so the
                // outer impl body's `}` is never mistaken for a method's
                // inner one. An impl method must carry a body (E0035 on a
                // missing one), so `allow_bodyless` is false.
                self.parse_fn_decl(false);
                continue;
            }
            if self.at(SyntaxKind::Const) {
                // An impl const member (`const markers = [ … ]`) supplying a
                // trait's `TraitConst` slot: an optional type annotation and a
                // mandatory initializer, block-style (no `;`) like an impl
                // method (`plan_literals` §2).
                self.parse_impl_const();
                continue;
            }
            if self.at(SyntaxKind::LBrace) {
                // Stray bare block at between-methods position — almost
                // certainly a user-error. Brace-balance through it as
                // one Error region so the impl body loop doesn't lose
                // sync with its own closing `}`.
                self.emit_error_at_cursor(
                    "E0046",
                    "expected `fn` or `const` to start an impl member, or `}`",
                );
                self.builder.start_node(SyntaxKind::Error);
                self.skip_brace_balanced_block();
                self.builder.finish_node();
                continue;
            }
            // Any other stray token — emit ONE diagnostic for the whole
            // run (debt #10 / gap G5: the token-at-a-time recovery this
            // replaced cascaded a single bad member into ~20 E0046s, one
            // per remaining token on the line), then skip to the next
            // `fn` / `}` boundary as one Error node so the impl body loop
            // resyncs there instead of re-diagnosing every token in
            // between. The CST stays byte-complete: every skipped token
            // lands inside the Error node.
            let span = self.cursor_span();
            self.diagnostics.push(Diagnostic::error(
                "E0046",
                "expected `fn` or `const` to start an impl member, or `}`",
                span,
            ));
            self.builder.start_node(SyntaxKind::Error);
            while !self.at_eof()
                && !self.at(SyntaxKind::Fn)
                && !self.at(SyntaxKind::Const)
                && !self.at(SyntaxKind::RBrace)
            {
                self.bump();
            }
            self.builder.finish_node();
        }
    }

    /// `const Name (: TypeExpr)? = Expr` — an impl const member (`plan_literals`
    /// §2) supplying a trait's `TraitConst` slot. The type annotation is
    /// OPTIONAL (unlike the module-level `ConstDecl`: the trait slot already
    /// fixes the type), the initializer is mandatory, and there is no trailing
    /// `;` — a block-style member like an impl method. Reuses the const-decl
    /// codes E0083 (name) and E0085 (`=`); the value is any slice-10 expression.
    fn parse_impl_const(&mut self) {
        self.builder.start_node(SyntaxKind::ImplConst);
        self.bump(); // consume `const`
        self.expect(
            SyntaxKind::Ident,
            "E0083",
            "expected constant name (identifier) after `const`",
        );
        // Optional `: TypeExpr` annotation (the trait slot fixes the type).
        if self.at(SyntaxKind::Colon) {
            self.bump();
            self.parse_type_expr();
        }
        if self.expect(
            SyntaxKind::Eq,
            "E0085",
            "expected `=` in constant declaration",
        ) {
            self.parse_expr(0);
        }
        self.builder.finish_node();
    }

    fn skip_brace_balanced_block(&mut self) {
        // Assumes the cursor sits on a `{`. Consumes through the matching
        // `}` (or EOF), pushing every token into the active builder
        // frame so the CST stays byte-complete across the recovered
        // region. Duplicated from `trait_decl::skip_brace_balanced` to
        // keep production helpers local to their owning module; the
        // pattern is small and the duplication makes each module
        // self-contained for review.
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
