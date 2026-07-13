//! Accessors for the `newtype` and `type` declaration heads (Q4 carve-up,
//! 2026-05-29 — `docs/types.md` · "Five type-declaration keywords") plus the
//! shared **generic-parameter** projection every type declaration uses.
//!
//! Separated from [`crate::ast`] (the cross-decl name / `from_node` shape) and
//! [`crate::data_variants`] (the `data` variant walk) so each declaration
//! family's body projection lives next to its consumers — here, the resolver's
//! type-decl lowering and the type-stage lift.
//!
//! A generic-parameter list `<T, size: Size>` mixes two kinds in one syntactic
//! slot: an ordinary **type parameter** (`T`, a bare binder) and a **named
//! lowercase value parameter** (`size: Size`, a binder with a `: TypeExpr`
//! annotation). The annotation is what fixes the kind — the parser appends it
//! as a sibling node so the binder Ident stays a direct child
//! (`crate::Parser::parse_generic_params`). [`TypeParam`] carries both, and
//! [`generic_params`] pairs each binder with its following annotation, if any.

use ck_lex::SyntaxKind;

use crate::ast::{DataDecl, NameToken, RecordDecl, first_ident_token};
use crate::bodies::TypeRef;
use crate::{SyntaxChild, SyntaxNode};

/// A `newtype Name<…> composes …` declaration head (Q4 carve-up): an opaque
/// primitive type. Lives in the module's flat top-level namespace like a
/// `record` / `data`.
#[derive(Debug, Clone, Copy)]
pub struct NewtypeDecl<'a>(&'a SyntaxNode);

/// A `type Name<…> = TypeExpr` transparent alias declaration head (Q4 carve-up).
#[derive(Debug, Clone, Copy)]
pub struct TypeAliasDecl<'a>(&'a SyntaxNode);

impl<'a> NewtypeDecl<'a> {
    pub(crate) const fn new(node: &'a SyntaxNode) -> Self {
        Self(node)
    }
    const fn node(self) -> &'a SyntaxNode {
        self.0
    }
    /// The declared name token (first direct `Ident`), or `None` if malformed.
    #[must_use]
    pub fn name(self) -> Option<NameToken> {
        first_ident_token(self.0)
    }
}

impl<'a> TypeAliasDecl<'a> {
    pub(crate) const fn new(node: &'a SyntaxNode) -> Self {
        Self(node)
    }
    const fn node(self) -> &'a SyntaxNode {
        self.0
    }
    /// The declared name token (first direct `Ident`), or `None` if malformed.
    #[must_use]
    pub fn name(self) -> Option<NameToken> {
        first_ident_token(self.0)
    }
}

/// One generic-parameter binder of a type declaration: its name token and, for
/// a named lowercase value parameter, its `: TypeExpr` annotation. A bare
/// binder (no annotation) is a **type parameter**; an annotated binder is a
/// **value parameter** whose annotation names the value's declared type.
#[derive(Debug, Clone, Copy)]
pub struct TypeParam<'a> {
    name: NameToken,
    annotation: Option<&'a SyntaxNode>,
}

impl<'a> TypeParam<'a> {
    /// The binder's name token (`T`, `size`).
    #[must_use]
    pub const fn name(self) -> NameToken {
        self.name
    }

    /// The `: TypeExpr` annotation, if this is a named lowercase value
    /// parameter. `None` for an ordinary type parameter. A `Some` is the
    /// declared type of the value the parameter pins (`Size` in `size: Size`).
    #[must_use]
    pub fn annotation(self) -> Option<TypeRef<'a>> {
        self.annotation.and_then(TypeRef::from_node)
    }

    /// The **head identifier** of this parameter's value-type annotation
    /// (`Size` in `size: Size`, `String` in `size: String<12>`), or `None` for
    /// a type parameter (no annotation). The resolver interns this to record
    /// the value parameter's declared-type name in [`crate`]-external
    /// `GenericParamDecl`; the type lift resolves the name against module scope.
    #[must_use]
    pub fn annotation_head(self) -> Option<NameToken> {
        self.annotation.and_then(first_ident_deep)
    }
}

/// The first `Ident` token anywhere in `node`'s subtree, in pre-order. Used to
/// read a value-parameter annotation's head name (`Size` from the `TypeExpr`
/// wrapping a `TypePath`). A bare value-type annotation is a single-segment
/// path, so the first `Ident` is its head.
fn first_ident_deep(node: &SyntaxNode) -> Option<NameToken> {
    for child in &node.children {
        match child {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                return Some(NameToken { span: t.span });
            }
            SyntaxChild::Node(n) => {
                if let Some(found) = first_ident_deep(n.as_ref()) {
                    return Some(found);
                }
            }
            SyntaxChild::Token(_) => {}
        }
    }
    None
}

/// The generic-parameter binders of a type declaration node, in source order.
/// Empty when the declaration has no `<…>` list. Each binder pairs with the
/// `TypeExpr` annotation that immediately follows it inside the
/// [`GenericParams`](SyntaxKind::GenericParams) node, so a named lowercase
/// value parameter (`size: Size`) reads its declared type and a bare type
/// parameter (`T`) reads `None`.
#[must_use]
pub fn generic_params(decl_node: &SyntaxNode) -> Vec<TypeParam<'_>> {
    let Some(list) = decl_node.children.iter().find_map(|child| match child {
        SyntaxChild::Node(n) if n.kind == SyntaxKind::GenericParams => Some(n.as_ref()),
        _ => None,
    }) else {
        return Vec::new();
    };
    let mut params: Vec<TypeParam<'_>> = Vec::new();
    for child in &list.children {
        match child {
            // A binder Ident opens a new parameter (annotation filled by a
            // following TypeExpr, if any).
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => params.push(TypeParam {
                name: NameToken { span: t.span },
                annotation: None,
            }),
            // A `TypeExpr` / `UnionType` node is the `: TypeExpr` annotation of
            // the most recent binder — it makes that binder a value parameter.
            SyntaxChild::Node(n)
                if matches!(
                    n.kind,
                    SyntaxKind::TypeExpr | SyntaxKind::UnionType | SyntaxKind::TupleType
                ) =>
            {
                if let Some(last) = params.last_mut() {
                    last.annotation = Some(n.as_ref());
                }
            }
            _ => {}
        }
    }
    params
}

impl<'a> DataDecl<'a> {
    /// The data type's generic parameters (with kinds), in source order.
    /// Supersedes the names-only [`Self::generic_param_names`] for consumers
    /// that need the type/value kind split.
    #[must_use]
    pub fn generic_params(self) -> Vec<TypeParam<'a>> {
        generic_params(self.node())
    }
}

impl<'a> NewtypeDecl<'a> {
    /// The newtype's generic parameters, in source order (`<T, size: Size>`).
    #[must_use]
    pub fn generic_params(self) -> Vec<TypeParam<'a>> {
        generic_params(self.node())
    }

    /// Whether this newtype is a **scalar leaf** — one carrying a
    /// `{ size, signed, float }` machine-attribute block (`Floor.ck`). A leaf is
    /// the irreducible machine type every other type is built from; its repr is
    /// read from the block, not from a lower type.
    #[must_use]
    pub fn is_leaf(self) -> bool {
        self.leaf_attrs_node().is_some()
    }

    /// The `LeafAttrs` block node, if this newtype is a scalar leaf.
    fn leaf_attrs_node(self) -> Option<&'a SyntaxNode> {
        self.0.children.iter().find_map(|child| match child {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::LeafAttrs => Some(n.as_ref()),
            _ => None,
        })
    }

    /// The integer value of the `size:` leaf attribute (the logical bit width),
    /// if present. Read as a decimal literal off the source `src`.
    #[must_use]
    pub fn leaf_size(self, src: &str) -> Option<u64> {
        self.leaf_int_attr("size", src)
    }

    /// The boolean value of the `signed:` leaf attribute, if present.
    #[must_use]
    pub fn leaf_signed(self, src: &str) -> Option<bool> {
        self.leaf_bool_attr("signed", src)
    }

    /// The boolean value of the `float:` leaf attribute, if present.
    #[must_use]
    pub fn leaf_float(self, src: &str) -> Option<bool> {
        self.leaf_bool_attr("float", src)
    }

    /// The set of attribute names present in the leaf block, in source order —
    /// used by the closed-leaf-set arch-test to assert every leaf carries the
    /// complete `{ size, signed, float }` record.
    #[must_use]
    pub fn leaf_attr_names(self, src: &str) -> Vec<String> {
        let Some(block) = self.leaf_attrs_node() else {
            return Vec::new();
        };
        block
            .children
            .iter()
            .filter_map(|child| match child {
                SyntaxChild::Node(n) if n.kind == SyntaxKind::LeafAttr => {
                    leaf_attr_name(n.as_ref(), src)
                }
                _ => None,
            })
            .collect()
    }

    fn leaf_int_attr(self, key: &str, src: &str) -> Option<u64> {
        let value = self.leaf_attr_value(key, src)?;
        value.parse().ok()
    }

    fn leaf_bool_attr(self, key: &str, src: &str) -> Option<bool> {
        match self.leaf_attr_value(key, src)? {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }

    /// The raw source text of the value token of the `key` leaf attribute.
    fn leaf_attr_value(self, key: &str, src: &'a str) -> Option<&'a str> {
        let block = self.leaf_attrs_node()?;
        block.children.iter().find_map(|child| match child {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::LeafAttr => {
                (leaf_attr_name(n.as_ref(), src).as_deref() == Some(key))
                    .then(|| leaf_attr_value_token(n.as_ref(), src))
                    .flatten()
            }
            _ => None,
        })
    }

    /// The alias target of a `newtype Name = TypeExpr` leaf (`usize` in
    /// `newtype Handle = usize`), if this newtype has one. `None` for a scalar
    /// leaf (attr block), a `composes`-only newtype, or a bare opaque newtype.
    #[must_use]
    pub fn alias_target(self) -> Option<TypeRef<'a>> {
        self.0.children.iter().find_map(|child| match child {
            SyntaxChild::Node(n)
                if matches!(
                    n.kind,
                    SyntaxKind::TypeExpr | SyntaxKind::UnionType | SyntaxKind::TupleType
                ) =>
            {
                TypeRef::from_node(n.as_ref())
            }
            _ => None,
        })
    }

    /// The **named-tuple representation** of this newtype — the
    /// `(| position: usize, len: usize |)` in `newtype String<size: Size> =
    /// (| position: usize, len: usize |) composes …` (`plan_values_02` §2a /
    /// §4a: the rep is spelled, never compiler-known-by-name). `Some` only
    /// when the `=` target is a tuple type whose components are **all
    /// labeled** — the named tuple, whose components are addressed by name. A
    /// positional tuple target (`= (| u8, u8 |)`) and every non-tuple target
    /// stay a plain [`Self::alias_target`].
    #[must_use]
    pub fn rep(self) -> Option<TypeRef<'a>> {
        let target = self.alias_target()?;
        let components = target.tuple_labeled_components();
        (!components.is_empty() && components.iter().all(|(label, _)| label.is_some()))
            .then_some(target)
    }

    /// The **head names** of the traits this newtype `composes`, in source
    /// order (`Sized` in `newtype String<size: Size> = (| … |) composes
    /// Sized<String, size>, Equals`). Empty when there is no `composes`
    /// clause. Same shared `composes` projection a `record` / `data` / `trait`
    /// head reads.
    pub fn composed_traits(self) -> impl Iterator<Item = NameToken> + 'a {
        crate::ast::composes_clause_names(self.0)
    }
}

/// The name (first `Ident`) of a `LeafAttr` entry, as owned source text.
fn leaf_attr_name(attr: &SyntaxNode, src: &str) -> Option<String> {
    attr.children.iter().find_map(|child| match child {
        SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
            Some(src[t.span.start.to_usize()..t.span.end.to_usize()].to_string())
        }
        _ => None,
    })
}

/// The value token text (`IntLit` / `TrueKw` / `FalseKw`) of a `LeafAttr`.
fn leaf_attr_value_token<'a>(attr: &SyntaxNode, src: &'a str) -> Option<&'a str> {
    attr.children.iter().find_map(|child| match child {
        SyntaxChild::Token(t)
            if matches!(
                t.kind,
                SyntaxKind::IntLit | SyntaxKind::TrueKw | SyntaxKind::FalseKw
            ) =>
        {
            Some(&src[t.span.start.to_usize()..t.span.end.to_usize()])
        }
        _ => None,
    })
}

impl<'a> RecordDecl<'a> {
    /// The record's generic parameters, in source order (`record Pair<A, B>`).
    /// N1 registers these uniformly with the other type-declaration kinds (the
    /// `TY4c` prerequisite filled in the call the record arm previously
    /// skipped), so a record's `<T, size: Size>` reaches the type lift the same
    /// way a `data` / `newtype`'s does.
    #[must_use]
    pub fn generic_params(self) -> Vec<TypeParam<'a>> {
        generic_params(self.node())
    }
}

impl<'a> TypeAliasDecl<'a> {
    /// The alias's generic parameters, in source order (`type Result<T> = …`).
    #[must_use]
    pub fn generic_params(self) -> Vec<TypeParam<'a>> {
        generic_params(self.node())
    }

    /// The alias's target type — the `TypeExpr` / `UnionType` after `=`
    /// (`u64` in `type Id = u64`, `T or Error` in `type Result<T> = T or
    /// Error`). `None` for a malformed alias with no target (the parser
    /// already emitted E0116 / E0019). The generic-parameter list is a
    /// separate node, so the target is the first direct type-reference child.
    #[must_use]
    pub fn target(self) -> Option<TypeRef<'a>> {
        self.node().children.iter().find_map(|child| match child {
            SyntaxChild::Node(n)
                if matches!(
                    n.kind,
                    SyntaxKind::TypeExpr | SyntaxKind::UnionType | SyntaxKind::TupleType
                ) =>
            {
                TypeRef::from_node(n.as_ref())
            }
            _ => None,
        })
    }
}
