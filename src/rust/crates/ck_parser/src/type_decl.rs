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
//!                   ( LeafAttrs | `=` TypeExpr ComposesClause? )?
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
        // A `newtype` may mix in traits (`composes Collection<T, size>, Eq`),
        // never other newtypes (Q4 composition rule).
        if self.at(SyntaxKind::Composes) {
            self.parse_composes_clause();
        }
        // Three opaque-leaf tails (slice 1/2, `Floor.ck`):
        //   • `{ size: 8, signed: true, float: false }` — a scalar leaf's
        //     machine-attribute block (metadata, NOT a field record);
        //   • `= usize` — an alias leaf (`newtype Handle = usize`): a distinct
        //     identity over the same machine word;
        //   • (bare) — the classic opaque `newtype` with no attributes.
        if self.at(SyntaxKind::LBrace) {
            self.parse_leaf_attrs();
        } else if self.at(SyntaxKind::Eq) {
            self.bump(); // consume `=`
            self.parse_type_expr();
            // The authored order of root `Types.ck`: the representation
            // precedes the `composes` clause — `newtype String<size: Size> =
            // (| position: usize, len: usize |) composes Sized<String, size>,
            // …`. Accept the trailing clause here so a rep'd newtype can mix
            // in traits; the leading position above stays for a rep-less
            // `newtype List<T, size: Size> composes Collection<T, size>`.
            if self.at(SyntaxKind::Composes) {
                self.parse_composes_clause();
            }
        }
        self.builder.finish_node();
    }

    /// Parse a scalar leaf's `{ size: 8, signed: true, float: false }`
    /// machine-attribute block. Caller asserts the cursor is at `{`. Each entry
    /// is `Ident : (IntLit | TrueKw | FalseKw)` — a name paired with a literal
    /// token the leaf-repr accessors read directly. This is NOT a field record
    /// (no `.value` projection is minted); a leaf is opaque.
    fn parse_leaf_attrs(&mut self) {
        self.builder.start_node(SyntaxKind::LeafAttrs);
        self.bump(); // consume `{`
        loop {
            self.eat_trivia();
            if self.at(SyntaxKind::RBrace) {
                self.bump();
                break;
            }
            if self.at_eof() {
                self.emit_error_at_cursor("E0126", "expected `}` to close leaf-attribute block");
                break;
            }
            if self.at(SyntaxKind::Ident) {
                self.parse_leaf_attr();
                continue;
            }
            // Stray token — mirror the record-body recovery: one diagnostic,
            // wrap the offending token in an Error node, keep scanning.
            self.emit_error_at_cursor("E0127", "expected attribute name (identifier) or `}`");
            self.builder.start_node(SyntaxKind::Error);
            self.bump();
            self.builder.finish_node();
        }
        self.builder.finish_node();
    }

    fn parse_leaf_attr(&mut self) {
        self.builder.start_node(SyntaxKind::LeafAttr);
        self.bump(); // consume the attribute-name Ident (validated by caller)
        self.expect(
            SyntaxKind::Colon,
            "E0128",
            "expected `:` after attribute name",
        );
        self.eat_trivia();
        if matches!(
            self.current(),
            SyntaxKind::IntLit | SyntaxKind::TrueKw | SyntaxKind::FalseKw
        ) {
            self.bump(); // consume the literal value token
        } else {
            self.emit_error_at_cursor(
                "E0129",
                "expected an integer or boolean literal as an attribute value",
            );
        }
        if self.at(SyntaxKind::Comma) {
            self.bump();
        }
        self.builder.finish_node();
    }
}
