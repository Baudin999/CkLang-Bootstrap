//! Data-declaration variant accessors — the AST shape `data Name<T,…> { Variant
//! (, Variant)* ,? }` projects through here.
//!
//! Separated from [`crate::ast`] so the declaration-head wrappers in that file
//! stay focused on the cross-decl shape (name / `from_node`) and the data-
//! variant walk lives next to its consumers (the resolver's variant collection
//! and the type-stage's data-type lift).

use ck_lex::SyntaxKind;

use crate::ast::{DataDecl, NameToken};
use crate::{SyntaxChild, SyntaxNode, ast::first_ident_token};

impl<'a> DataDecl<'a> {
    /// The `data` declaration's variants, in source order. Each is a
    /// [`DataVariant`] wrapper.
    pub fn variants(self) -> impl Iterator<Item = DataVariant<'a>> {
        node_children(self.node()).filter_map(DataVariant::from_node)
    }

    /// The `data` declaration's generic-parameter binder name tokens, in
    /// source order. Empty for a non-generic `data` (`data Color { Red, Green }`).
    pub fn generic_param_names(self) -> impl Iterator<Item = NameToken> + 'a {
        node_children(self.node())
            .filter(|n| n.kind == SyntaxKind::GenericParams)
            .flat_map(|gp| {
                gp.children.iter().filter_map(|child| match child {
                    SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                        Some(NameToken { span: t.span })
                    }
                    _ => None,
                })
            })
    }
}

/// A `Variant` slot inside a [`DataDecl`] body — a variant name token plus
/// optionally a positional or named-field payload. The wrapper exposes the
/// shape downstream stages need (the local name and the payload arity); the
/// per-slot types are read by the type lift when it needs them, not by N1.
#[derive(Debug, Clone, Copy)]
pub struct DataVariant<'a>(&'a SyntaxNode);

impl<'a> DataVariant<'a> {
    /// View `node` as a data variant, or `None` if it is a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::DataVariant).then_some(Self(node))
    }

    /// The variant's name token (first direct `Ident`). A malformed variant
    /// (no name) yields `None`; the parser already diagnosed it.
    #[must_use]
    pub fn name(self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The variant's payload arity: 0 for a bare variant (`None`), the
    /// number of type slots for a positional payload (`Some(T)` → 1), or
    /// the number of named fields for a named-field payload
    /// (`Auth { reason, attempts }` → 2). The lift produces an empty record
    /// (`Maybe::None`) when this is 0; a payload-bearing variant is a
    /// generic record in TY6.
    #[must_use]
    pub fn payload_arity(self) -> usize {
        for child in &self.0.children {
            if let SyntaxChild::Node(n) = child {
                match n.kind {
                    SyntaxKind::VariantPositional => {
                        return node_children(n)
                            .filter(|c| c.kind == SyntaxKind::TypeExpr)
                            .count();
                    }
                    SyntaxKind::VariantNamed => {
                        return node_children(n)
                            .filter(|c| c.kind == SyntaxKind::RecordField)
                            .count();
                    }
                    _ => {}
                }
            }
        }
        0
    }
}

/// Direct child *nodes* of `node`, skipping terminal tokens — mirrors the
/// helper in [`crate::ast`] (kept local so the data-variant projection has
/// no inward dependency on the rest of the ast module).
fn node_children(node: &SyntaxNode) -> impl Iterator<Item = &SyntaxNode> {
    node.children.iter().filter_map(|child| match child {
        SyntaxChild::Node(n) => Some(n.as_ref()),
        SyntaxChild::Token(_) => None,
    })
}
