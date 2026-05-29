//! Type-declaration productions for two of the five type-declaration
//! keywords (Q4 lock 2026-05-29, `docs/types.md`): `type` (alias) and
//! `newtype` (opaque-bodied primitive). The other three —
//! `record` / `data` / `trait` — keep their existing homes (`lib.rs`,
//! `trait_decl.rs`); these two are new keywords and get their own file so
//! `lib.rs` stays under the architectural per-file line cap (R3).
//!
//! Grammar (locked in `docs/types.md` · "Five type-declaration keywords"):
//!
//! ```text
//! TypeAliasDecl ::= type Name GenericParams? = TypeExpr
//! NewtypeDecl   ::= newtype Name GenericParams? ComposesClause?
//! ```
//!
//! A `type` alias names an existing type — `type Id = u64` makes `Id` and
//! `u64` interchangeable, no new entity. The RHS is any type expression,
//! so `type Result<T> = T or Error` and `type Name = String<12>` parse via
//! the shared `parse_type_expr`. A `newtype` is an opaque primitive: it has
//! **no** `{ Field* }` body (the representation is the runtime's concern),
//! only an optional `composes` clause mixing in traits
//! (`newtype List<T, size: Size> composes Collection<T, size>, Eq`). Both
//! reuse the shared `parse_generic_params` (so a lowercase named parameter
//! like `Role<tag: Name>` parses for free) and `parse_composes_clause`.
//!
//! Diagnostic codes introduced here continue the parser registry
//! (`docs/impl/03-parser.md#diagnostic-codes`): **E0115** (missing alias
//! name), **E0116** (missing `=` in an alias), **E0117** (missing newtype
//! name). A missing RHS type after `=` reuses E0019 from `parse_type_expr`.

use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    pub(super) fn parse_type_alias_decl(&mut self) {
        self.builder.start_node(SyntaxKind::TypeAliasDecl);
        self.bump(); // consume `type`
        self.expect(
            SyntaxKind::Ident,
            "E0115",
            "expected type alias name (identifier) after `type`",
        );
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_params();
        }
        if self.at(SyntaxKind::Eq) {
            self.bump(); // consume `=`
            self.parse_type_expr();
        } else {
            self.emit_error_at_cursor("E0116", "expected `=` in type alias");
        }
        self.builder.finish_node();
    }

    pub(super) fn parse_newtype_decl(&mut self) {
        self.builder.start_node(SyntaxKind::NewtypeDecl);
        self.bump(); // consume `newtype`
        self.expect(
            SyntaxKind::Ident,
            "E0117",
            "expected newtype name (identifier) after `newtype`",
        );
        if self.at(SyntaxKind::LAngle) {
            self.parse_generic_params();
        }
        // A `newtype` has no body — the representation is opaque. It may
        // mix in traits (`composes Collection<T, size>, Eq`), never other
        // newtypes (Q4 composition rule). The header ends after the
        // optional composes clause.
        if self.at(SyntaxKind::Composes) {
            self.parse_composes_clause();
        }
        self.builder.finish_node();
    }
}
