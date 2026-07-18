//! The contextual **name slot** — the one generic "keyword-as-name" path.
//!
//! Owner ruling 2026-07-18: *"`not` is contextual in name position."* In a
//! NAME slot — a `fn` declaration's name (module fn, trait method, impl
//! method) and a method-call selector (`a.not()`) — `not` is an ordinary
//! identifier; **everywhere else** (expression / operator position) it stays
//! the hard keyword the lexer emits. This module holds the single mechanism
//! that expresses that: [`Parser::expect_name`] plus its
//! [`is_contextual_name_kw`] set, so no name slot special-cases a specific
//! keyword and the contextual set is defined in exactly one place. Consumed
//! by `fn_decl` (E0029), `trait_decl` (E0041), and `expr` (E0051).
//!
//! Lives in its own file (the same reason the productions do) so `lib.rs`
//! stays under the architectural per-file line cap (R3).

use ck_lex::{SyntaxKind, Token};

use crate::Parser;

impl Parser {
    /// Accept an identifier in a **name slot** — a `fn` declaration's name
    /// or a method-call selector (`a.not()`). An ordinary `Ident` is
    /// consumed as-is; a *contextual-name keyword* ([`is_contextual_name_kw`]
    /// — today only `not`) is consumed too, but re-emitted into the CST as a
    /// `SyntaxKind::Ident` via [`Self::bump_as`], so every downstream
    /// name-reader treats it as the plain identifier it is *in this position*
    /// while the keyword keeps its reserved meaning everywhere else. Anything
    /// else emits `code`/`message` exactly as [`Parser::expect`] would.
    ///
    /// This is the single generic "keyword-as-name" path: no name slot
    /// special-cases a specific keyword; the contextual set lives in one
    /// place, [`is_contextual_name_kw`].
    pub(super) fn expect_name(&mut self, code: &'static str, message: &'static str) -> bool {
        if self.at(SyntaxKind::Ident) {
            self.bump();
            true
        } else if is_contextual_name_kw(self.current()) {
            self.bump_as(SyntaxKind::Ident);
            true
        } else {
            self.emit_error_at_cursor(code, message);
            false
        }
    }

    /// Like [`Parser::bump`], but re-tags the consumed token with `kind` in
    /// the CST. The span (and therefore the source text the token slices back
    /// to) is unchanged — only the `SyntaxKind` is rewritten. The sole caller
    /// is [`Self::expect_name`], which retags a contextual-name keyword to
    /// `Ident` so downstream name-readers (which key on `SyntaxKind::Ident`)
    /// see the plain identifier the keyword is in a name slot.
    fn bump_as(&mut self, kind: SyntaxKind) {
        self.eat_trivia();
        if let Some(tok) = self.tokens.get(self.cursor).copied() {
            if tok.kind == SyntaxKind::Eof {
                return;
            }
            self.builder.token(Token {
                kind,
                span: tok.span,
            });
            self.cursor += 1;
        }
    }
}

/// True iff `kind` is a hard keyword that is nonetheless legal as an ordinary
/// identifier in *name position* — a `fn` name slot or a method-call selector
/// — while remaining a reserved keyword in every other position (owner ruling
/// 2026-07-18). This is the single, generic definition of the contextual-name
/// set; [`Parser::expect_name`] is its only consumer, so widening the set
/// (should the owner ever rule another keyword contextual) is a one-line edit
/// here — never a per-callsite `== "not"` probe. Today the set is exactly `not`.
const fn is_contextual_name_kw(kind: SyntaxKind) -> bool {
    matches!(kind, SyntaxKind::Not)
}
