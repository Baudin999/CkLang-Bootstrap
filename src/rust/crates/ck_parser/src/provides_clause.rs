//! Slice-28 production: the `provides Effect` clause on a module header.
//!
//! The grammar (locked in `docs/modules.md#provider-modules-mod-name-provides-effect`,
//! resolving a doc conflict 2026-05-24) is
//!
//! ```text
//! ModuleHeader   ::= mod Ident ProvidesClause?
//! ProvidesClause ::= provides TypePath GenericArgs?
//! ```
//!
//! `mod X provides Effect` is a **header clause**, not a top-level
//! declaration with a brace-delimited body. `docs/modules.md` is the
//! authority on module structure, and it forces this shape: a provider
//! module needs no header file because "the effect is the header; the
//! provider must implement exactly its operations" — the *file* is the
//! provider, and its top-level `fn`s are the operation implementations.
//! v1 ships no `mod { ... }` blocks inside files, so a braced
//! `mod X provides Effect { ... }` declaration cannot exist; the clause
//! hangs off the file's own `mod Name` header and the operations parse as
//! ordinary [`crate::SyntaxKind::FnDecl`]s.
//!
//! Two shape decisions:
//!
//! - **The effect reference reuses `impl`'s shape.** `parse_type_path` for
//!   the head plus an *optional* `parse_generic_args` mirrors `ImplDecl`,
//!   except the generic args are optional here: a standard effect (`File`,
//!   `Net`, `Log`) carries none, and only the marker effect `Alloc<Ctx>`
//!   carries them (whereas every `impl` requires its `<TypeArgs>`). The
//!   path and args are direct children of [`SyntaxKind::ProvidesClause`],
//!   matching the locked grammar one-for-one. That the provided effect
//!   name resolves project-globally to one `effect` declaration
//!   (`docs/effects.md#name-uniqueness`), and that the file's operations
//!   mirror that effect's signatures, are semantic checks for a later
//!   pass — the parser captures the shape and accepts a multi-segment path
//!   without comment, the same stance every other production takes.
//!
//! - **The clause is optional and lives off the header.** Its absence is
//!   not an error (a regular module has no `provides`); `parse_module_header`
//!   in `lib.rs` calls in only when the cursor is at `provides`. The
//!   production lives here, not in `lib.rs`, so the crate root stays under
//!   the architectural per-file line cap (R3), the same reason every
//!   declaration production since slice 7 has its own file.
//!
//! Diagnostic code introduced by this slice (E0101): see the canonical
//! table in `docs/impl/03-parser.md#diagnostic-codes`. A malformed generic
//! list after the effect name reuses the slice-5 E0020.

use ck_lex::SyntaxKind;

use crate::Parser;

impl Parser {
    /// `provides TypePath GenericArgs?`. Caller asserts the cursor is at
    /// `provides`.
    pub(super) fn parse_provides_clause(&mut self) {
        self.builder.start_node(SyntaxKind::ProvidesClause);
        self.bump(); // consume `provides`
        self.eat_trivia();
        if self.at(SyntaxKind::Ident) {
            self.parse_type_path();
            if self.at(SyntaxKind::LAngle) {
                self.parse_generic_args();
            }
        } else {
            self.emit_error_at_cursor(
                "E0101",
                "expected effect name (identifier) after `provides`",
            );
        }
        self.builder.finish_node();
    }
}
