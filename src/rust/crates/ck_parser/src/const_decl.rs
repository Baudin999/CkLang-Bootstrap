//! Slice-25 production: module-level `const` declaration.
//!
//! The grammar (locked in `docs/modules.md`) is
//!
//! ```text
//! const Name : TypeExpr = Expr ;
//! ```
//!
//! A `const` is a module-level binding: a name, a mandatory type
//! annotation, a value expression, and a `;` terminator. The annotation
//! is mandatory for the same reason function parameters are
//! (`docs/syntax.md#function-declaration-rules`): there is no inference
//! at module boundaries. The value reuses the slice-10 Pratt expression
//! parser, and the terminator reuses the statement-`;` convention so a
//! module-level binding ends the same way a `let` binding does.
//!
//! Productions live in their own file (alongside `fn_decl.rs`) so
//! `lib.rs` stays under the architectural per-file line cap (R3). The
//! type / expression helpers on [`crate::Parser`] are reused unchanged.
//!
//! Diagnostic codes introduced by this slice (E0083..E0086): see the
//! canonical table in `docs/impl/03-parser.md#diagnostic-codes`.

use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    pub(super) fn parse_const_decl(&mut self) {
        self.builder.start_node(SyntaxKind::ConstDecl);
        self.bump(); // consume `const`
        self.expect(
            SyntaxKind::Ident,
            "E0083",
            "expected constant name (identifier) after `const`",
        );
        // Mandatory `: TypeExpr` annotation — no module-boundary inference.
        self.expect(
            SyntaxKind::Colon,
            "E0084",
            "expected `:` after constant name",
        );
        self.parse_type_expr();
        // `= Expr` value. A missing `=` stops the value parse so the
        // surrounding top-level loop can recover on the next decl keyword;
        // the slice-10 E0048 ("expected expression") covers a missing RHS.
        if self.expect(
            SyntaxKind::Eq,
            "E0085",
            "expected `=` in constant declaration",
        ) {
            self.parse_expr(0);
        }
        // Mandatory `;` terminator, uniform with `LetStmt`. A const is a
        // binding, and bindings end in `;`; a distinct code from the
        // statement E0055 keeps the per-code stable-message rule intact —
        // the slot's grammatical role is "terminate a top-level const",
        // not "terminate a block statement".
        self.expect(
            SyntaxKind::Semicolon,
            "E0086",
            "expected `;` to terminate constant declaration",
        );
        self.builder.finish_node();
    }
}
