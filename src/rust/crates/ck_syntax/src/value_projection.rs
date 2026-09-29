//! The **parameter projection** in a generic value slot: `a.size` in
//! `fn dot(a: List<Int>, b: List<Int, a.size>)` (`docs/05-control.md`, "A type
//! may name an earlier parameter").
//!
//! The parser keeps it one [`SyntaxKind::GenericValueExpr`] atom holding
//! `Ident Dot Ident`, so arithmetic over it nests like any other operand. Every
//! reader of a value slot asks this file whether an atom is a projection, so
//! none of them can mistake `a.size` for the name `a` or the name `size`.

use ck_span::Span;

use crate::{SyntaxChild, SyntaxKind, SyntaxNode};

/// The `(parameter, field)` name spans of a projection atom `a.size`, or
/// `None` for any other node.
#[must_use]
pub fn value_slot_projection(node: &SyntaxNode) -> Option<(Span, Span)> {
    if node.kind != SyntaxKind::GenericValueExpr
        || node
            .children
            .iter()
            .any(|c| matches!(c, SyntaxChild::Node(_)))
    {
        return None;
    }
    let mut tokens = node.children.iter().filter_map(|c| match c {
        SyntaxChild::Token(t) if !crate::bodies::is_trivia(t.kind) => Some(t),
        _ => None,
    });
    match (tokens.next(), tokens.next(), tokens.next(), tokens.next()) {
        (Some(param), Some(dot), Some(field), None)
            if param.kind == SyntaxKind::Ident
                && dot.kind == SyntaxKind::Dot
                && field.kind == SyntaxKind::Ident =>
        {
            Some((param.span, field.span))
        }
        _ => None,
    }
}

/// Whether `node` is a value-slot atom carrying a `.`: a projection, or the
/// malformed `a.` the parser already refused. A reader that folds a slot or
/// binds its names must read neither one as a bare name.
#[must_use]
pub fn is_projection_atom(node: &SyntaxNode) -> bool {
    node.kind == SyntaxKind::GenericValueExpr
        && node
            .children
            .iter()
            .any(|c| matches!(c, SyntaxChild::Token(t) if t.kind == SyntaxKind::Dot))
}
