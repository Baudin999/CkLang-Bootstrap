//! The `TypeRef → Ty` lift — TY2's projection from the source-faithful CST
//! type-position node into the checker's [`Ty`] IR.
//!
//! Each top-level entry point — [`lift_type_ref`] over an optional [`TypeRef`]
//! that returns [`Ty::Unit`] when absent (the `-> Unit` rule of
//! [TY2](../../../../docs/impl/type-system/TY2-synthesis-core.md)), and
//! [`lift_required_type_ref`] over a present [`TypeRef`] — produces a `Ty` from
//! a `TypeExpr` or `UnionType` CST node. Unsupported shapes (lambdas, raw
//! generics, function-type literals not yet in the parser, …) lift to
//! [`Ty::Unknown`] **silently** — N3/N4 already diagnosed any ill-formed type
//! position, and the absorbing-`Unknown` invariant lets the rest of TY2 keep
//! threading without cascading a second diagnostic.
//!
//! Nominal resolution: a path's head identifier is looked up in the current
//! module's [`ModuleScope`]. A match on a [`ItemRef::Type`] becomes a
//! [`Ty::Nominal`]; everything else — primitives by text, unknown heads, paths
//! that span `::` — falls through to the cases above. Cross-module type paths
//! (`Mod::Type`) are the wider type-position resolution gated on a later slice
//! (see `docs/impl/resolution/README.md`); TY2 lifts those to [`Ty::Unknown`].
//!
//! **TY3 extension — generic-parameter binders.** A path head whose identifier
//! matches a generic-parameter binder in the surrounding `fn` signature lifts
//! to [`Ty::Var`], not [`Ty::Unknown`] and not a nominal lookup. The map is
//! passed as a [`GenericParamMap`]; the empty map (an empty `[]`) recovers
//! TY2's pre-generics behavior verbatim, so non-generic signatures pay nothing.

use ck_hir::{Interner, ItemRef, ModuleScope, Symbol};
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeRef};

use crate::{Primitive, Ty, TypeVarId};

/// One generic-parameter binder lifted from a `fn`'s [`SyntaxKind::GenericParams`]
/// node: the interned binder name, the [`TypeVarId`] the signature pass
/// allocated, and the binder's source span (the secondary-label target for
/// **E0706**). Stored as a small `Vec` rather than a `HashMap` because most
/// signatures have zero or one type parameter and linear scan beats a hash
/// lookup for tiny lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenericParam {
    pub name: Symbol,
    pub var: TypeVarId,
    pub decl_span: Span,
}

/// The set of generic-parameter binders visible at a [`TypeRef`] lift site.
/// A `&[]` slice recovers the non-generic lift path. Constructed by the
/// signature pass (one map per `fn`); read-only at every lift site.
pub type GenericParamMap<'a> = &'a [GenericParam];

/// Lift an optional [`TypeRef`] (e.g. a function's `return_type()` or a
/// `let x: T` annotation) into a [`Ty`]. A missing return type reads `Unit` (the
/// implicit-`Unit` rule from `docs/syntax.md#statements`); a missing let
/// annotation reads as "no expected type" and is the caller's concern.
#[must_use]
pub fn lift_type_ref(
    type_ref: Option<TypeRef<'_>>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Ty {
    type_ref.map_or(Ty::Unit, |tr| {
        lift_required_type_ref(tr, src, scope, interner, generics)
    })
}

/// Lift a present [`TypeRef`] into a [`Ty`]. A union member set lifts via
/// [`Ty::union`] (member-set normalized and `Unknown`-absorbing); a single
/// `TypeExpr` lifts via [`lift_type_expr`] below.
#[must_use]
pub fn lift_required_type_ref(
    type_ref: TypeRef<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Ty {
    if type_ref.is_union() {
        let members: Vec<Ty> = type_ref
            .members()
            .map(|m| lift_type_expr(m.node(), src, scope, interner, generics))
            .collect();
        Ty::union(members)
    } else {
        lift_type_expr(type_ref.node(), src, scope, interner, generics)
    }
}

/// Lift one single-type `TypeExpr` (no `or`). The shape is `TypePath
/// GenericArgs?`. A turbofish-free path's head identifier is the type name.
fn lift_type_expr(
    node: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Ty {
    debug_assert_eq!(node.kind, SyntaxKind::TypeExpr);
    let Some(path) = first_node_of_kind(node, SyntaxKind::TypePath) else {
        return Ty::Unknown;
    };
    let segments = type_path_segments(path, src);
    if segments.len() != 1 {
        // Qualified type paths (`Net::Tcp::Socket`) are the wider
        // type-position resolution slice, not TY2's. Lift to `Unknown` so the
        // body still types vacuously.
        return Ty::Unknown;
    }
    let head = segments[0];

    // Generic argument list, if any.
    let generic_args = first_node_of_kind(node, SyntaxKind::GenericArgs);

    // TY3: a path head that names a generic-parameter binder lifts to its
    // allocated `TypeVarId`. Done before the primitive lookup so a binder named
    // `Int` (degenerate but legal at this level) still resolves to the binder —
    // the resolver would catch that shadow at N3 with E03xx; we just respect
    // the lexically-closest-wins rule.
    if generic_args.is_none()
        && let Some(var) = lookup_generic_param(head, interner, generics)
    {
        return Ty::Var(var);
    }

    if let Some(ty) = primitive_from_name(head) {
        // A primitive does not accept generic arguments (today's `Int` /
        // `String` / etc. are all kind `*`). Treat any args as unsupported.
        return if generic_args.is_some() {
            Ty::Unknown
        } else {
            ty
        };
    }

    // Nominal lookup: the head names a top-level type in the current module.
    let sym = interner.intern(head);
    let Some(entry) = scope.lookup(sym) else {
        return Ty::Unknown;
    };
    let ItemRef::Type(type_id) = entry.item else {
        return Ty::Unknown;
    };

    let args: Vec<Ty> = match generic_args {
        Some(args_node) => generic_arg_members(args_node)
            .map(|m| lift_required_type_ref(m, src, scope, interner, generics))
            .collect(),
        None => Vec::new(),
    };

    // TY3: a `data` type at type position lowers to its variant union — that
    // is the "data is sugar" rule from
    // `docs/impl/type-system/type-representation.md#data-is-tagging-not-a-subtype-lattice`.
    // `Maybe<Int>` in a let annotation lifts to `Maybe::Some<Int> or
    // Maybe::None`; the same case-2 assignability check that handles every
    // other tag-membership flow then accepts a bare `Maybe::None` value into
    // the slot. A non-`data` (a `record`) has no entry in `data_info` and
    // stays a plain nominal.
    if let Some(union) = expand_data_type(type_id, &args, interner) {
        return union;
    }
    Ty::nominal(type_id, args)
}

/// Expand a `data` type's nominal handle into its lowered union of variant
/// records: `data Maybe<T> { Some(T), None }` referenced as `Maybe<Int>`
/// expands to `Maybe::Some<Int> or Maybe::None`. Returns `None` for a type
/// the interner has no [`DataInfo`] for (a plain `record`, or a `data`
/// declaration N1 has not yet walked).
///
/// The per-variant payload is reread from the parent's CST when TY6 lands
/// payload-bearing variant lifts; TY3's payload-free path needs only the
/// variant `TypeId`s and their (empty) argument list, which [`DataInfo`]
/// carries verbatim. The substitution of `parent_args` into each variant's
/// own type arguments happens at TY6's lift-time; payload-free variants
/// (zero arity) ignore `parent_args` because they hold no parent type
/// parameter. The lift therefore produces a partial union for a
/// payload-bearing data type today; it stays sound (every payload-free
/// member is correctly listed; payload-bearing members fall back to a
/// non-generic nominal placeholder that `assignable` still accepts via case
/// 2 for the payload-free flow being exercised). TY6 swaps the placeholder
/// for the substituted record once payload lifts run.
pub(crate) fn expand_data_type(
    parent: ck_hir::TypeId,
    parent_args: &[Ty],
    interner: &Interner,
) -> Option<Ty> {
    let info = interner.data_info(parent)?;
    let mut members: Vec<Ty> = Vec::with_capacity(info.variants.len());
    for v in &info.variants {
        let variant_args: Vec<Ty> = if v.payload_arity == 0 {
            // Payload-free variant: non-generic, no parent args threaded.
            Vec::new()
        } else {
            // Payload-bearing: TY6 will substitute parent args into the
            // variant's per-slot signature. For now, thread the parent's
            // args so the variant's TypeId-with-args round-trips identity
            // under case 1, even though the per-slot field types are not
            // yet checked. The payload-free flow this slice exercises
            // never reads these slots.
            parent_args.to_vec()
        };
        members.push(Ty::nominal(v.type_id, variant_args));
    }
    Some(Ty::union(members))
}

/// Look up `name` in `generics`. A linear scan suffices: the map is at most a
/// handful of binders (Rust-style `<T, U>` rarely exceeds two or three).
fn lookup_generic_param(
    name: &str,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Option<TypeVarId> {
    if generics.is_empty() {
        return None;
    }
    let sym = interner.intern(name);
    generics.iter().find(|p| p.name == sym).map(|p| p.var)
}

/// The built-in spellings TY2 lifts directly, without any nominal lookup. The
/// set mirrors `docs/types.md`: primitive scalars, the `String` / `EmptyString`
/// split, the unit type, and the `Nothing` stack-termination marker.
fn primitive_from_name(name: &str) -> Option<Ty> {
    Some(match name {
        "Int" => Ty::Primitive(Primitive::Int),
        "I32" => Ty::Primitive(Primitive::I32),
        "I64" => Ty::Primitive(Primitive::I64),
        "U16" => Ty::Primitive(Primitive::U16),
        "F64" => Ty::Primitive(Primitive::F64),
        "Bool" => Ty::Primitive(Primitive::Bool),
        "Char" => Ty::Primitive(Primitive::Char),
        "String" => Ty::String,
        "EmptyString" => Ty::EmptyString,
        "Unit" => Ty::Unit,
        "Nothing" => Ty::Nothing,
        _ => return None,
    })
}

/// Every identifier segment of a [`SyntaxKind::TypePath`] (the parser wraps
/// `Ident (:: Ident)*` in one node). The vector lets the caller distinguish a
/// single-segment path from a multi-segment one in one read.
fn type_path_segments<'a>(path: &'a SyntaxNode, src: &'a str) -> Vec<&'a str> {
    debug_assert_eq!(path.kind, SyntaxKind::TypePath);
    let mut out = Vec::new();
    for child in &path.children {
        if let SyntaxChild::Token(t) = child
            && t.kind == SyntaxKind::Ident
        {
            out.push(&src[t.span.start.to_usize()..t.span.end.to_usize()]);
        }
    }
    out
}

/// Iterate the [`TypeExpr`](SyntaxKind::TypeExpr) / [`UnionType`](SyntaxKind::UnionType)
/// children of a [`GenericArgs`](SyntaxKind::GenericArgs) list, each wrapped as
/// a [`TypeRef`]. The parser's grammar puts one type per argument slot.
fn generic_arg_members(args_node: &SyntaxNode) -> impl Iterator<Item = TypeRef<'_>> {
    debug_assert_eq!(args_node.kind, SyntaxKind::GenericArgs);
    args_node.children.iter().filter_map(|child| match child {
        SyntaxChild::Node(n) => TypeRef::from_node(n.as_ref()),
        SyntaxChild::Token(_) => None,
    })
}

/// The first direct child node of `node` whose kind is `kind` — local
/// utility, mirrors the same helper in `ck_syntax::bodies` (kept local so the
/// crate boundary stays clean).
fn first_node_of_kind(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    node.children.iter().find_map(|child| match child {
        SyntaxChild::Node(n) if n.kind == kind => Some(n.as_ref()),
        _ => None,
    })
}
