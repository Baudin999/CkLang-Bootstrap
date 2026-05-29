//! Pattern-position CST projections — the resolver's view of `match` arms,
//! `let` binders, and `catch` binders. Split out of `bodies.rs` (which keeps
//! the expression-position projections) so each file stays under the R3
//! per-file line-count cap; the two halves share the small node-walking
//! helpers ([`child_nodes`], [`first_node`], [`node_of_kind`]) and the
//! [`NameToken`] accessor.

use crate::SyntaxNode;
use crate::ast::{NameToken, first_ident_token};
use crate::bodies::{child_nodes, first_node, node_of_kind};
use ck_lex::SyntaxKind;

/// What a pattern-position node is, from the resolver's point of view.
#[derive(Debug, Clone, Copy)]
pub enum Pat<'a> {
    /// A bare identifier — binds a fresh local.
    Ident(IdentPattern<'a>),
    /// A constructor pattern (`Some(x)`, `Point { x, y }`): the head is a
    /// constructor reference (deferred to N4); the payload binds locals.
    Cons(ConsPattern<'a>),
    /// One field slot of a record-shaped constructor pattern.
    Field(FieldPattern<'a>),
    /// A `..rest` element — binds `rest` if a binder follows.
    Rest(RestPattern<'a>),
    /// A `pat : Type` assertion — binds `pat`; the type is resolved later.
    TypeAssert(TypeAssertPattern<'a>),
    /// A `[ … ]` list pattern — each element binds in turn.
    List(ListPattern<'a>),
    /// `_` — matches without binding.
    Wildcard,
    /// A literal pattern — matches without binding.
    Literal,
    /// Any other node (e.g. parser error recovery) — binds nothing.
    Other,
}

/// Classify a pattern-position `node` for the resolver.
#[must_use]
pub fn classify_pat(node: &SyntaxNode) -> Pat<'_> {
    match node.kind {
        SyntaxKind::IdentPattern => Pat::Ident(IdentPattern(node)),
        SyntaxKind::ConsPattern => Pat::Cons(ConsPattern(node)),
        SyntaxKind::FieldPattern => Pat::Field(FieldPattern(node)),
        SyntaxKind::RestPattern => Pat::Rest(RestPattern(node)),
        SyntaxKind::TypeAssertPattern => Pat::TypeAssert(TypeAssertPattern(node)),
        SyntaxKind::ListPattern => Pat::List(ListPattern(node)),
        SyntaxKind::WildcardPattern => Pat::Wildcard,
        SyntaxKind::LiteralPattern => Pat::Literal,
        _ => Pat::Other,
    }
}

/// A bare-identifier pattern. In a binding position it introduces a local; the
/// resolver treats every `IdentPattern` as a binder (disambiguating a bare
/// no-payload variant reference needs variant collection, deferred to N4).
#[derive(Debug, Clone, Copy)]
pub struct IdentPattern<'a>(pub(crate) &'a SyntaxNode);

impl IdentPattern<'_> {
    /// The bound name, or `None` if malformed.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }
}

/// A constructor pattern: a path head plus an optional positional
/// (`PatternArgList`) or record-shaped (`FieldPatternList`) payload.
#[derive(Debug, Clone, Copy)]
pub struct ConsPattern<'a>(pub(crate) &'a SyntaxNode);

impl<'a> ConsPattern<'a> {
    /// The constructor's sub-patterns (positional args or field patterns), in
    /// order. The path head itself is a constructor reference resolved by the
    /// qualified-path pass, not a binder, so it is intentionally excluded.
    pub fn subpatterns(&self) -> impl Iterator<Item = &'a SyntaxNode> {
        node_of_kind(self.0, SyntaxKind::PatternArgList)
            .or_else(|| node_of_kind(self.0, SyntaxKind::FieldPatternList))
            .into_iter()
            .flat_map(child_nodes)
    }
}

/// One field slot inside a record-shaped pattern: `name` (pun — binds `name`)
/// or `name : subpattern` (binds the sub-pattern; `name` is the field).
#[derive(Debug, Clone, Copy)]
pub struct FieldPattern<'a>(pub(crate) &'a SyntaxNode);

impl<'a> FieldPattern<'a> {
    /// The nested value pattern, if the slot is the explicit `name : pat`
    /// form. `None` for the pun form `name`.
    #[must_use]
    pub fn value(&self) -> Option<&'a SyntaxNode> {
        first_node(self.0)
    }

    /// The field name token — the bound local in the pun form.
    #[must_use]
    pub fn name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }
}

/// A `..` rest element, optionally capturing the remainder into a binder.
#[derive(Debug, Clone, Copy)]
pub struct RestPattern<'a>(pub(crate) &'a SyntaxNode);

impl RestPattern<'_> {
    /// The capture binder (`..rest`), or `None` for a bare `..`.
    #[must_use]
    pub fn binder(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }
}

/// A `pat : Type` type-asserting pattern.
#[derive(Debug, Clone, Copy)]
pub struct TypeAssertPattern<'a>(pub(crate) &'a SyntaxNode);

impl<'a> TypeAssertPattern<'a> {
    /// The inner pattern (the first child node, before the `:`). The asserted
    /// type is a later-pass concern.
    #[must_use]
    pub fn inner(&self) -> Option<&'a SyntaxNode> {
        first_node(self.0)
    }
}

/// A `[ … ]` list pattern.
#[derive(Debug, Clone, Copy)]
pub struct ListPattern<'a>(pub(crate) &'a SyntaxNode);

impl<'a> ListPattern<'a> {
    /// The element patterns, in order (ordinary patterns and `..rest`).
    pub fn elements(&self) -> impl Iterator<Item = &'a SyntaxNode> {
        child_nodes(self.0)
    }
}
