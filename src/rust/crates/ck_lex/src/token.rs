//! The [`Token`] struct: a [`SyntaxKind`](crate::SyntaxKind) paired with its
//! source [`Span`]. Split out of `syntax_kind.rs` to keep that file under the
//! per-file line-count cap (architectural rule R3) as the `SyntaxKind` enum
//! grows with each new production.

use ck_span::Span;

use crate::SyntaxKind;

/// A lex token. Kind + span only; identifier text and literal values are
/// re-sliced from the source via `span` when needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: SyntaxKind,
    pub span: Span,
}
