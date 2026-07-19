//! Field / member-access CST projections — the `record` body-field and
//! `composes` accessors plus the `MemberExpr` value form.
//!
//! A child module of [`crate::ast`] (not a sibling) so it can reach the
//! `RecordDecl` tuple field and the parent's `child_nodes` / `first_ident_token`
//! helpers; split out only to keep `ast.rs` under architectural rule R3's file
//! line-count cap. The shared `RecordField` slot itself stays in the parent.

use ck_lex::SyntaxKind;

use super::{
    ImplConst, NameToken, RecordDecl, RecordField, TraitDecl, child_nodes, first_ident_token,
};
use crate::{SyntaxChild, SyntaxNode};
use ck_lex::SyntaxKind as Kind;

/// The initializer accessor for an [`ImplConst`] member, split here (beside the
/// other `= value` readers) to keep `ast.rs` under R3's line cap.
impl<'a> ImplConst<'a> {
    /// The impl const's initializer expression (the node after `=`), or `None`
    /// if malformed. An optional type annotation is a node *before* the `=`, so
    /// the shared [`value_after_eq`] reader skips it. The `LiteralClaims` settle
    /// pass that consumes this value is a later slice.
    #[must_use]
    pub fn value(&self) -> Option<&'a SyntaxNode> {
        value_after_eq(self.0)
    }
}

/// The `= default` value accessor for a [`RecordField`], split here (with the
/// other field-slot projections) to keep `ast.rs` under R3's line cap.
impl<'a> RecordField<'a> {
    /// The field's `= default` value expression (the node after `=`), or `None`
    /// when the field declares no default. The type annotation is a [`TypeRef`]
    /// *before* the `=`, so scanning for the first node after the `Eq` token
    /// correctly skips it. A present-but-malformed default (a bare `=` with no
    /// expression) the parser already diagnosed (`E0048`) yields `None`. TY6
    /// type-checks the returned expression against the field's declared type and
    /// uses its presence to suppress the missing-field diagnostic (`E0716`).
    #[must_use]
    pub fn value(&self) -> Option<&'a SyntaxNode> {
        value_after_eq(self.0)
    }
}

/// The first node child appearing after the field's `=` token — the shared
/// reader behind a record/state field's `= default` value (the type annotation
/// is a node *before* the `=`, so this skips it).
fn value_after_eq(node: &SyntaxNode) -> Option<&SyntaxNode> {
    let mut seen_eq = false;
    for child in &node.children {
        match child {
            SyntaxChild::Token(t) if t.kind == Kind::Eq => seen_eq = true,
            SyntaxChild::Node(n) if seen_eq => return Some(n.as_ref()),
            _ => {}
        }
    }
    None
}

/// The head-name tokens of a `composes` clause that is a direct child of
/// `node` — the `Identified` in `… composes Identified, Show { … }`. The **one**
/// projection shared by every declaration head that spells `composes`
/// (`record` / `trait` / `data`); each calls it through its own
/// `composed_traits()` accessor. Empty when there is no `ComposesClause` child.
/// A composed trait's own generic arguments live in a nested `GenericArgs`
/// node, so only each trait's head `Ident` surfaces here, never the types it is
/// parameterised by.
pub(crate) fn composes_clause_names(node: &SyntaxNode) -> impl Iterator<Item = NameToken> + '_ {
    child_nodes(node)
        .find(|n| n.kind == SyntaxKind::ComposesClause)
        .into_iter()
        .flat_map(|clause| {
            clause.children.iter().filter_map(|child| match child {
                SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                    Some(NameToken { span: t.span })
                }
                _ => None,
            })
        })
}

impl<'a> TraitDecl<'a> {
    /// The **head names** of the other traits this trait `composes`, in source
    /// order (`Identified` in `trait Entity composes Identified { … }`). A trait
    /// composing another trait contributes that trait's fields transitively to
    /// every type that composes it (`docs/types.md` — `composes` mixes in
    /// traits). Empty when the trait composes nothing. Same shared `composes`
    /// projection a `record` / `data` head reads; N1 records these names (not
    /// `TraitId`s) and `TY4c` resolves them against module scope.
    pub fn composed_traits(&self) -> impl Iterator<Item = NameToken> + 'a {
        composes_clause_names(self.0)
    }
}

impl<'a> RecordDecl<'a> {
    /// The underlying CST node — the shared generic-param projection
    /// (`crate::type_decls`) reaches the `<…>` list through it.
    #[must_use]
    pub(crate) const fn node(self) -> &'a SyntaxNode {
        self.0
    }

    /// The record's body **fields**, in source order — each a
    /// [`SyntaxKind::RecordField`] slot (`x: Int`), the same node a `trait`
    /// body emits. An empty record (`record Unit {}`) yields none. The N1
    /// field-set collection (`TY4c` prerequisite) walks this projection to
    /// allocate one `FieldId` per field; the type stage lifts each field's
    /// type from [`RecordField::ty`] lazily (`docs/records.md`).
    pub fn fields(&self) -> impl Iterator<Item = RecordField<'a>> {
        child_nodes(self.0).filter_map(RecordField::from_node)
    }

    /// The **head names** of the traits this record `composes`, in source
    /// order (`Timestamped` in `record Event composes Timestamped { … }`).
    /// Empty when there is no `composes` clause. A composed trait may carry
    /// generic arguments (`composes Collection<T, size>`) — those live in a
    /// nested [`SyntaxKind::GenericArgs`] node, so only the trait's own head
    /// `Ident` token surfaces here, never the types it is parameterised by.
    ///
    /// The N1 collection records these names (not `TraitId`s): item collection
    /// is a single pass, so a composed trait may be declared later in the
    /// module or imported and have no handle yet — name resolution to a
    /// `TraitId` is deferred to `TY4c`, mirroring how a value parameter's
    /// declared type is stored by name (`docs/traits.md#trait-fields`).
    pub fn composed_traits(&self) -> impl Iterator<Item = NameToken> + 'a {
        composes_clause_names(self.0)
    }
}

/// A member-access expression (`MemberExpr`): `Receiver . field`. The bare
/// access (`r.f`) is the field-read form the N6 lowering projects to
/// [`ck_hir`]'s `FieldAccess`; the method-call form `r.f(...)` wraps this node
/// in a [`crate::CallExpr`] and stays its own path (the parser layers the call
/// postfix over the member postfix), so lowering keeps the two distinct. Lives
/// next to [`RecordField`] — both are field-name projections the type stage
/// (`TY4c` / `TY6`) resolves against a type.
#[derive(Debug, Clone, Copy)]
pub struct MemberExpr<'a>(&'a SyntaxNode);

impl<'a> MemberExpr<'a> {
    /// View `node` as a member access, or `None` for a different kind.
    #[must_use]
    pub fn from_node(node: &'a SyntaxNode) -> Option<Self> {
        (node.kind == SyntaxKind::MemberExpr).then_some(Self(node))
    }

    /// The receiver expression — the node before the `.` (`r` in `r.f`).
    #[must_use]
    pub fn receiver(&self) -> Option<&'a SyntaxNode> {
        child_nodes(self.0).next()
    }

    /// The accessed field-name token — the `Ident` after the `.`. The receiver
    /// is a child *node*, so the first direct `Ident` token is the field name.
    /// `None` for a positional tuple access (`t.0`), whose selector is an
    /// `IntLit` read by [`Self::component_index`].
    #[must_use]
    pub fn field_name(&self) -> Option<NameToken> {
        first_ident_token(self.0)
    }

    /// The positional tuple-component index token — the `IntLit` after the `.`
    /// (`0` in `t.0`, `(| a, b |).1`). `None` for a named access (`r.field`),
    /// whose selector is an `Ident` read by [`Self::field_name`]. The receiver
    /// is a child *node*, so the first direct `IntLit` token is the index.
    #[must_use]
    pub fn component_index(&self) -> Option<NameToken> {
        self.0.children.iter().find_map(|child| match child {
            crate::SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit => {
                Some(NameToken { span: t.span })
            }
            _ => None,
        })
    }
}
