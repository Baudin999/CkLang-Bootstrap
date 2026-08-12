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

use crate::ast::NameToken;
use crate::bodies::{TypeRef, child_nodes};
use crate::{SyntaxChild, SyntaxKind, SyntaxNode};

impl<'a> TypeRef<'a> {
    /// `true` if this reference wraps a function type `Fn(T, U) -> R`. The lift
    /// branches on this before the single/union split, exactly as it does for a
    /// tuple: a function type's parameter and return types are its own child
    /// type references.
    #[must_use]
    pub fn is_fn(self) -> bool {
        self.node().kind == SyntaxKind::FnType
    }

    /// The parameter type references of a [`SyntaxKind::FnType`], in source
    /// order — every child but the LAST, which is the return type. Empty for a
    /// non-function `TypeRef`, and for a malformed one whose return type never
    /// parsed (there is then nothing to call a parameter).
    #[must_use]
    pub fn fn_param_types(self) -> Vec<TypeRef<'a>> {
        let mut parts = self.fn_type_parts();
        parts.pop();
        parts
    }

    /// The return type reference of a [`SyntaxKind::FnType`] — its LAST child.
    /// `None` for a non-function `TypeRef` or a malformed one that never
    /// reached its `-> R`.
    #[must_use]
    pub fn fn_return_type(self) -> Option<TypeRef<'a>> {
        self.fn_type_parts().pop()
    }

    /// Every child type reference of a [`SyntaxKind::FnType`], in source order:
    /// the parameters then the return type. The `Fn` / `(` / `,` / `)` / `->`
    /// tokens are skipped by [`child_nodes`], so position alone separates them.
    fn fn_type_parts(self) -> Vec<TypeRef<'a>> {
        if !self.is_fn() {
            return Vec::new();
        }
        child_nodes(self.node())
            .filter_map(TypeRef::from_node)
            .collect()
    }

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

    /// The ordered components of a [`SyntaxKind::TupleType`], each paired with
    /// its label (`a` in `(| a: T |)`), in source order. A positional
    /// component pairs with `None`. Empty for a non-tuple `TypeRef`.
    ///
    /// This is the projection the **named tuple** reads (`plan_values_02` §2a:
    /// `(| position: u8, size: usize |)` is the named, sealed spelling —
    /// distinct from `Tuple<u8, usize>`): where the label matters — a
    /// `newtype`'s representation — the caller pairs each component's name
    /// with its type reference instead of dropping the label tokens.
    #[must_use]
    pub fn tuple_labeled_components(self) -> Vec<(Option<NameToken>, TypeRef<'a>)> {
        if !self.is_tuple() {
            return Vec::new();
        }
        let mut out = Vec::new();
        // A label is a direct `Ident` token of the `TupleType` node (the
        // component's type is a following node); a `,` closes the component,
        // so a pending label never leaks across components.
        let mut pending: Option<NameToken> = None;
        for child in &self.node().children {
            match child {
                SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                    pending = Some(NameToken { span: t.span });
                }
                SyntaxChild::Token(t) if t.kind == SyntaxKind::Comma => {
                    pending = None;
                }
                SyntaxChild::Node(n) => {
                    if let Some(tref) = TypeRef::from_node(n.as_ref()) {
                        out.push((pending.take(), tref));
                    }
                }
                SyntaxChild::Token(_) => {}
            }
        }
        out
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
