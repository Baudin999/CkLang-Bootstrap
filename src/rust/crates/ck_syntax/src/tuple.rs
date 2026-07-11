//! CST projections for the structural `Tuple` grammar (Stage G): the
//! [`TupleExpr`] literal wrapper and the [`TypeRef`] tuple-type accessors. A
//! cohesive home for the one grammar concern, split from [`crate::bodies`] to
//! keep both files under the architectural per-file line cap (R3) — the same
//! split as `ast/actors.rs` / `ast/mock.rs`.
//!
//! A tuple is **structural**: identity is by its ordered component types, not by
//! name. Component **labels** (`a:` in `(| a: T |)`) are `Ident` tokens, so the
//! [`child_nodes`] walker skips them automatically — the accessors here yield
//! only the component payloads.

use crate::bodies::{TypeRef, child_nodes};
use crate::{SyntaxKind, SyntaxNode};

impl<'a> TypeRef<'a> {
    /// `true` if this reference wraps a structural `Tuple` type `(| T, U |)`.
    /// The lift branches on this before the single/union split, since a tuple's
    /// components are its own child type references ([`Self::tuple_components`]).
    #[must_use]
    pub fn is_tuple(self) -> bool {
        self.node().kind == SyntaxKind::TupleType
    }

    /// The ordered component type references of a [`SyntaxKind::TupleType`], in
    /// source order — labels are tokens, skipped by [`child_nodes`]. Empty for a
    /// non-tuple `TypeRef`.
    pub fn tuple_components(self) -> impl Iterator<Item = TypeRef<'a>> + 'a {
        let node = if self.is_tuple() {
            Some(self.node())
        } else {
            None
        };
        node.into_iter()
            .flat_map(child_nodes)
            .filter_map(TypeRef::from_node)
    }
}

/// A structural `Tuple` literal (`TupleExpr`): `(| e1, e2 |)` /
/// `(| a: e1, b: e2 |)`. Positional, heterogeneous, with optional component
/// labels; identity is by the ordered component *values'* types, not by label.
/// Lowers by the generic value-type law (a positional word-sequence).
#[derive(Debug, Clone, Copy)]
pub struct TupleExpr<'a>(&'a SyntaxNode);

impl<'a> TupleExpr<'a> {
    /// View `node` as a tuple literal, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::TupleExpr).then_some(Self(node))
    }

    /// The component value expressions, in order. Labels (`a:` in `(| a: e |)`)
    /// are `Ident` tokens, so [`child_nodes`] skips them automatically.
    pub fn components(&self) -> impl Iterator<Item = &'a SyntaxNode> {
        child_nodes(self.0)
    }
}
