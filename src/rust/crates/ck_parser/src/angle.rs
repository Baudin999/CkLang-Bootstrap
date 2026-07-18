//! Nested-generic close-angle handling (operators B1).
//!
//! The `<<` / `>>` shift glyphs lex as one token each ([`SyntaxKind::LAngleAngle`]
//! / [`SyntaxKind::RAngleAngle`]) so a content-driven operator set can claim
//! them. That collides with nested generics, whose close reads as `>>`
//! (`List<List<T>>`, `receive<List<Todo::Task, 12>>`, the turbofish `::<…>>`).
//! The standard fix: lex `>>` whole and let the generic-argument / generic-
//! parameter close split it into two `>`s on demand. Splitting is the ONLY
//! extra mechanism the shift glyphs cost the parser; it lives here so the
//! `lib.rs` cursor core stays under the R3 per-file cap.

use ck_lex::{SyntaxKind, Token};
use ck_span::{BytePos, Span};

use crate::Parser;

impl Parser {
    /// True iff the cursor sits on a generic-list closer — a single `>`
    /// ([`SyntaxKind::RAngle`]) or the first `>` of a `>>`
    /// ([`SyntaxKind::RAngleAngle`], a nested-generic close such as
    /// `List<List<T>>`).
    pub(crate) fn at_close_angle(&self) -> bool {
        matches!(self.current(), SyntaxKind::RAngle | SyntaxKind::RAngleAngle)
    }

    /// Consume exactly ONE close-angle `>`. A [`SyntaxKind::RAngle`] is bumped
    /// whole; a [`SyntaxKind::RAngleAngle`] (`>>`) is split — the first `>` is
    /// emitted into the tree and the token under the cursor is rewritten to the
    /// remaining `>` (a `RAngle`), left in place for the enclosing generic list
    /// to consume as its own close. Spans stay contiguous and lossless. Caller
    /// has verified [`Self::at_close_angle`].
    pub(crate) fn bump_close_angle(&mut self) {
        self.eat_trivia();
        let Some(tok) = self.tokens.get(self.cursor).copied() else {
            return;
        };
        if tok.kind == SyntaxKind::RAngleAngle {
            let mid = BytePos(tok.span.start.0.saturating_add(1));
            let first = Token {
                kind: SyntaxKind::RAngle,
                span: Span::new(self.file, tok.span.start, mid),
            };
            self.builder.token(first);
            // Leave the second `>` at the cursor for the outer close.
            self.tokens[self.cursor] = Token {
                kind: SyntaxKind::RAngle,
                span: Span::new(self.file, mid, tok.span.end),
            };
        } else {
            self.builder.token(tok);
            self.cursor += 1;
        }
    }
}
