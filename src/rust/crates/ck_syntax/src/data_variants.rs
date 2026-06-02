//! Data-declaration variant accessors — the AST shape `data Name<T,…> { Variant
//! (, Variant)* ,? }` projects through here.
//!
//! Separated from [`crate::ast`] so the declaration-head wrappers in that file
//! stay focused on the cross-decl shape (name / `from_node`) and the data-
//! variant walk lives next to its consumers (the resolver's variant collection
//! and the type-stage's data-type lift).

use ck_lex::SyntaxKind;

use crate::ast::{DataDecl, NameToken, RecordField, composes_clause_names};
use crate::{SyntaxChild, SyntaxNode, TypeRef, ast::first_ident_token};

impl<'a> DataDecl<'a> {
    /// The `data` declaration's variants, in source order. Each is a
    /// [`DataVariant`] wrapper.
    pub fn variants(self) -> impl Iterator<Item = DataVariant<'a>> {
        node_children(self.node()).filter_map(DataVariant::from_node)
    }

    /// The **head names** of the traits this `data` declaration `composes`, in
    /// source order (`Equals` in `data Maybe composes Equals { … }`). Empty when
    /// it composes nothing. A `data … composes Equals` / `composes Hash`
    /// auto-derives field-by-field-over-each-variant-payload (`TY4c`); the same
    /// shared `composes` projection a `record` / `trait` head reads.
    pub fn composed_traits(self) -> impl Iterator<Item = NameToken> + 'a {
        composes_clause_names(self.node())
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
    /// The variant's **named**-payload field slots, in source order — each a
    /// [`RecordField`] (`Auth { reason: String, attempts: Int }` → two). Empty
    /// for a bare (`None`) or positional (`Some(T)`) variant. The auto-derive
    /// field-rules pass (`TY4c` E0711) reads each field's name + type to check
    /// the payload is itself `Equals` / `Hash`.
    pub fn named_payload_fields(self) -> impl Iterator<Item = RecordField<'a>> {
        self.payload_node(SyntaxKind::VariantNamed)
            .into_iter()
            .flat_map(node_children)
            .filter_map(RecordField::from_node)
    }

    /// The variant's **positional**-payload type slots, in source order — each a
    /// [`TypeRef`] (`Some(T)` → one, `Pair(A, B)` → two). Empty for a bare or
    /// named-payload variant. The auto-derive field-rules pass (`TY4c` E0711)
    /// reads each type to check the payload is itself `Equals` / `Hash`; a
    /// positional slot carries no field name, so the diagnostic labels it by its
    /// rendered type.
    pub fn positional_payload_types(self) -> impl Iterator<Item = TypeRef<'a>> {
        self.payload_node(SyntaxKind::VariantPositional)
            .into_iter()
            .flat_map(node_children)
            .filter_map(TypeRef::from_node)
    }

    /// The variant's payload node of `kind` ([`SyntaxKind::VariantNamed`] or
    /// [`SyntaxKind::VariantPositional`]), if present.
    fn payload_node(self, kind: SyntaxKind) -> Option<&'a SyntaxNode> {
        node_children(self.0).find(|n| n.kind == kind)
    }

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
