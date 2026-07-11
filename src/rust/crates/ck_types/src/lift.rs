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

use ck_hir::{GenericParamDecl, Interner, ItemRef, ModuleScope, ParamKind, Symbol};
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeRef};

use crate::{ConstValue, Ty, TypeVarId};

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

/// Lift a present [`TypeRef`] into a [`Ty`]. A structural tuple `(| T, U |)`
/// lifts via [`Ty::tuple`] over its lifted components (recursively — a
/// component may itself be a union or a nested tuple); a union member set lifts
/// via [`Ty::union`] (member-set normalized and `Unknown`-absorbing); a single
/// `TypeExpr` lifts via [`lift_type_expr`] below.
#[must_use]
pub fn lift_required_type_ref(
    type_ref: TypeRef<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Ty {
    if type_ref.is_tuple() {
        // Component labels are cosmetic — identity is by the ordered component
        // types, so the lift walks only the component type references.
        let components: Vec<Ty> = type_ref
            .tuple_components()
            .map(|c| lift_required_type_ref(c, src, scope, interner, generics))
            .collect();
        return Ty::tuple(components);
    }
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

/// The single head identifier of a non-union, non-wildcard [`TypeRef`] — the
/// `Error` in `e: Error`. `None` for a union, a wildcard, a multi-segment path
/// (`Net::Tcp`), or a malformed node. Used by the trap typing to recognize the
/// `Error` existential by name (mirroring the `AssertViolation` name probe in
/// [`crate::check_util`], pending a well-known-`TypeId` registry).
#[must_use]
pub(crate) fn single_type_head_name<'a>(type_ref: TypeRef<'a>, src: &'a str) -> Option<&'a str> {
    if type_ref.is_union() {
        return None;
    }
    let path = first_node_of_kind(type_ref.node(), SyntaxKind::TypePath)?;
    let segments = type_path_segments(path, src);
    match segments.as_slice() {
        [single] => Some(single),
        _ => None,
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

    // A scalar spelling resolves through the well-known-scalar registry — the
    // DECLARED `Floor.ck` leaves (and the `Types.ck` scalar aliases, made
    // transparent by the resolve-side law), so a scalar is always in scope
    // without a module import. Consulted before the scope lookup, exactly
    // where the old compiler-atom primitives were.
    if let Some(ty) = well_known_scalar_ty(head, interner) {
        // A scalar leaf does not accept generic arguments (all are kind `*`).
        // Treat any args as unsupported.
        return if generic_args.is_some() {
            Ty::Unknown
        } else {
            ty
        };
    }

    // A DECLARED type or actor in module scope wins over the residual
    // `Ty`-level built-ins below: a module that declares
    // `newtype String<size: Size>` names *that* type, by the one generic
    // declaration-beats-fallback law — never a per-name carve-out. (The
    // values slice deletes the built-in fallback entirely once the root
    // stdlib declares `String<size>`; see `plan_values_02.md` §4a.)
    if let Some(ty) = lift_scope_head(head, generic_args, src, scope, interner, generics) {
        return ty;
    }

    // The four remaining `Ty`-level built-ins, as fallbacks only. None
    // accepts generic arguments.
    match builtin_ty(head) {
        Some(_) if generic_args.is_some() => Ty::Unknown,
        Some(ty) => ty,
        None => Ty::Unknown,
    }
}

/// Lift a type-position head that names a module-scope item: a declared
/// **actor** lifts to the manifest actor-reference type, a declared type to
/// its nominal (with a `data` head expanding to its variant union). Split out
/// of [`lift_type_expr`] so that dispatcher stays under the R4 function cap.
///
/// Returns `None` when the head names no type-like item in scope — nothing
/// declared, or a non-type entry (a `fn` / `const` sharing the flat
/// namespace) — so the caller can fall through to the residual built-ins.
fn lift_scope_head(
    head: &str,
    generic_args: Option<&SyntaxNode>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Option<Ty> {
    // Nominal lookup: the head names a top-level type in the current module.
    let sym = interner.intern(head);
    let entry = scope.lookup(sym)?;
    // MA2c: an annotation naming a declared **actor** (`w: World` — the
    // mock-as-parameter surface) lifts to the manifest actor-reference type,
    // the `Actor<T>` docs/actors.md calls "the thing send() is called on".
    // An actor takes no type arguments; a malformed `World<T>` fail-softs.
    if let ItemRef::Actor(actor_id) = entry.item {
        return Some(if generic_args.is_some() {
            Ty::Unknown
        } else {
            Ty::Actor(crate::ActorTarget::Declared(actor_id))
        });
    }
    let ItemRef::Type(type_id) = entry.item else {
        return None;
    };

    let args: Vec<Ty> = match generic_args {
        Some(args_node) => lift_generic_args(args_node, type_id, src, scope, interner, generics),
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
        return Some(union);
    }
    Some(Ty::nominal(type_id, args))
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

/// The spellings TY2 lifts ahead of the module-scope lookup: a **declared
/// scalar leaf** (or a transparent scalar alias) via the interner's
/// well-known-scalar registry — the one name→`TypeId` resolution surface,
/// populated from `Floor.ck` / `Types.ck` declarations, never a Rust table.
/// Consulted before scope so the alias-transparency law holds (`Size` IS the
/// `u16` leaf even though the alias also owns a scope entry).
fn well_known_scalar_ty(name: &str, interner: &mut Interner) -> Option<Ty> {
    let sym = interner.intern(name);
    interner
        .well_known_scalar(sym)
        .map(|id| Ty::nominal(id, Vec::new()))
}

/// The four remaining `Ty`-level built-ins, consulted only as a **fallback
/// after** the module-scope lookup (a declared type always wins): the
/// `String` / `EmptyString` split (owning slice: values — the `String<size>`
/// declaration collapses them, `plan_values_02.md` §4a), the unit type, and
/// the `Nothing` stack-termination marker.
fn builtin_ty(name: &str) -> Option<Ty> {
    Some(match name {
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

/// Lift a [`GenericArgs`](SyntaxKind::GenericArgs) list into the `args` of a
/// nominal, in source order. Each slot is one of:
///
/// - a **type argument** — a [`TypeExpr`](SyntaxKind::TypeExpr) /
///   [`UnionType`](SyntaxKind::UnionType) node, lifted recursively;
/// - a **value argument** — an `IntLit` token (`12` in `List<Int, 12>`),
///   lifted to a [`Ty::Value`] that pins the named lowercase value parameter at
///   this position. The parameter's name and declared type come from the head
///   type's [`generic_params`](Interner::generic_params); the declared type is
///   resolved against module scope here (where the full scope exists).
///
/// `String` / `_` value-or-wildcard slots are not yet lifted (string-valued
/// parameters and inference holes are later slices); they contribute
/// [`Ty::Unknown`], which is fail-soft and absorbing.
fn lift_generic_args(
    args_node: &SyntaxNode,
    head: ck_hir::TypeId,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Vec<Ty> {
    // Snapshot the head's params (small, `Copy`) so the immutable borrow ends
    // before the recursive lift takes `interner` mutably.
    let params: Vec<GenericParamDecl> = interner.generic_params(head).to_vec();
    let mut args = Vec::new();
    let mut slot = 0usize;
    for child in &args_node.children {
        match child {
            SyntaxChild::Node(n) => {
                if let Some(tref) = TypeRef::from_node(n.as_ref()) {
                    args.push(lift_required_type_ref(tref, src, scope, interner, generics));
                    slot += 1;
                }
            }
            SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit => {
                let text = &src[t.span.start.to_usize()..t.span.end.to_usize()];
                let value = ConstValue::Int(parse_int_literal(text));
                let (name, ty) = value_param_binding(params.get(slot), scope, interner);
                args.push(Ty::Value {
                    name,
                    ty: Box::new(ty),
                    value,
                });
                slot += 1;
            }
            // `Role<"Admin">` (string-valued) and `Sized<_, _>` (wildcard) are
            // later slices — fail-soft to `Unknown` for now.
            SyntaxChild::Token(t)
                if matches!(t.kind, SyntaxKind::StringLit | SyntaxKind::Underscore) =>
            {
                args.push(Ty::Unknown);
                slot += 1;
            }
            SyntaxChild::Token(_) => {}
        }
    }
    args
}

/// The `(name, declared-type)` of the value parameter at a use-site value slot.
/// Reads the parameter's name and declared-type head from `param` (the head
/// type's [`GenericParamDecl`] at this position) and resolves the declared type
/// against module scope. A missing or non-value parameter (a value argument
/// where a type parameter was declared — a kind mismatch a later TY check
/// diagnoses) falls soft to an empty name and [`Ty::Unknown`].
fn value_param_binding(
    param: Option<&GenericParamDecl>,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> (Symbol, Ty) {
    match param {
        Some(GenericParamDecl {
            name,
            kind: ParamKind::Value { ty },
        }) => (*name, resolve_named_type(*ty, scope, interner)),
        _ => (interner.intern(""), Ty::Unknown),
    }
}

/// Build the `List<Elem, Bound>` nominal a collection literal synthesizes to.
/// Looks up the built-in `List` type in module scope and pins its element type
/// and size bound; the size argument is built through the same
/// [`value_param_binding`] path a `List<Int, 12>` *annotation* takes, so a
/// literal's synthesized type is **identical** to the annotated one (and thus
/// assignable into it under invariant equality).
///
/// Returns [`Ty::Unknown`] (fail-soft) when no `List` type is in scope — the
/// same degradation a `List<Int, N>` annotation suffers until the
/// prelude/stdlib lands a `List` declaration. The literal therefore types
/// exactly as far as the annotation does today, no further.
pub(crate) fn list_literal_nominal(
    elem: Ty,
    bound: u64,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Ty {
    let list_sym = interner.intern("List");
    let Some(entry) = scope.lookup(list_sym) else {
        return Ty::Unknown;
    };
    let ItemRef::Type(list_id) = entry.item else {
        return Ty::Unknown;
    };
    // The `List` head's params are `<T, size: Size>`; the size value parameter
    // is the second slot. Reuse `value_param_binding` so the synthesized
    // `Ty::Value` carries the same name + declared type the annotation path
    // produces — identity, not just an equal `ConstValue`.
    let params: Vec<GenericParamDecl> = interner.generic_params(list_id).to_vec();
    let (name, ty) = value_param_binding(params.get(1), scope, interner);
    Ty::nominal(
        list_id,
        vec![
            elem,
            Ty::Value {
                name,
                ty: Box::new(ty),
                value: ConstValue::Int(bound),
            },
        ],
    )
}

/// Resolve an interned type **name** (a value parameter's declared-type head,
/// e.g. `Size`) into a [`Ty`], by the same precedence the type-position lift
/// applies: a well-known scalar by spelling (the alias-transparency law —
/// `type Size = u64` resolves to its target leaf's nominal), else a declared
/// type looked up in module scope, else a residual `Ty`-level built-in, else
/// [`Ty::Unknown`].
fn resolve_named_type(name: Symbol, scope: &ModuleScope, interner: &mut Interner) -> Ty {
    let text = interner.resolve(name).to_owned();
    if let Some(ty) = well_known_scalar_ty(&text, interner) {
        return ty;
    }
    if let Some(entry) = scope.lookup(name)
        && let ItemRef::Type(id) = entry.item
    {
        return Ty::nominal(id, Vec::new());
    }
    builtin_ty(&text).unwrap_or(Ty::Unknown)
}

/// Parse an `IntLit`'s source text into a `u64`, ignoring `_` digit
/// separators. The parser already validated the token shape; an overflowing or
/// otherwise unparsable literal falls soft to `0` (a later TY check owns the
/// range diagnostic).
pub(crate) fn parse_int_literal(text: &str) -> u64 {
    let cleaned: String = text.chars().filter(|c| *c != '_').collect();
    cleaned.parse().unwrap_or(0)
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

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::{ItemRef, ModuleData, SymbolEntry, Visibility};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::{BytePos, FileId};

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(0))
    }

    /// The declared leaf `name` resolves to, as a [`Ty`] (the fixtures'
    /// shorthand for "the i64 nominal", "the Bool nominal", …).
    fn scalar(interner: &mut Interner, name: &str) -> Ty {
        let sym = interner.intern(name);
        Ty::nominal(
            interner.well_known_scalar(sym).expect("leaf registered"),
            Vec::new(),
        )
    }

    fn type_entry(name: Symbol, id: ck_hir::TypeId) -> SymbolEntry {
        SymbolEntry {
            name,
            name_span: span(),
            item: ItemRef::Type(id),
            vis: Visibility::Public,
            has_header: true,
            has_impl: true,
        }
    }

    /// The first `TypeExpr` node in pre-order — the outer return type in the
    /// fixtures below (its inner type arguments nest beneath it).
    fn first_type_expr(node: &SyntaxNode) -> Option<&SyntaxNode> {
        if node.kind == SyntaxKind::TypeExpr {
            return Some(node);
        }
        node.children.iter().find_map(|c| match c {
            SyntaxChild::Node(n) => first_type_expr(n.as_ref()),
            SyntaxChild::Token(_) => None,
        })
    }

    /// A module scope with `Size` (id 30) and `newtype List<T, size: Size>`
    /// (id 20, params `[Type T, Value size: Size]`) registered — the minimal
    /// shape the bounded-collection value-argument lift reads.
    fn list_scope(interner: &mut Interner) -> ModuleScope {
        crate::scalar::tests::register_test_leaves(interner);
        let m_sym = interner.intern("M");
        let module = interner.alloc_module(ModuleData {
            name: m_sym,
            span: span(),
        });
        let size_sym = interner.intern("Size");
        let size_id = interner.alloc_type(ck_hir::TypeData {
            name: size_sym,
            span: span(),
        });
        let list_sym = interner.intern("List");
        let list_id = interner.alloc_type(ck_hir::TypeData {
            name: list_sym,
            span: span(),
        });
        let t_sym = interner.intern("T");
        let size_param_sym = interner.intern("size");
        interner.register_type_params(
            list_id,
            vec![
                GenericParamDecl {
                    name: t_sym,
                    kind: ParamKind::Type,
                },
                GenericParamDecl {
                    name: size_param_sym,
                    kind: ParamKind::Value { ty: size_sym },
                },
            ],
        );
        let mut scope = ModuleScope::new(module);
        scope.insert(type_entry(size_sym, size_id)).unwrap();
        scope.insert(type_entry(list_sym, list_id)).unwrap();
        scope
    }

    fn lift_return_type(src: &str, scope: &ModuleScope, interner: &mut Interner) -> Ty {
        let out = parse(FileId(0), lex(FileId(0), src));
        assert!(
            out.diagnostics.is_empty(),
            "parse diags: {:?}",
            out.diagnostics
        );
        let te = first_type_expr(&out.tree).expect("a TypeExpr in the fixture");
        let tref = TypeRef::from_node(te).expect("TypeExpr is a TypeRef");
        lift_required_type_ref(tref, src, scope, interner, &[])
    }

    #[test]
    fn bounded_collection_lifts_value_argument() {
        let mut interner = Interner::new();
        let scope = list_scope(&mut interner);
        let ty = lift_return_type(
            "mod M\nfn f() -> List<Int, 12> { x }\n",
            &scope,
            &mut interner,
        );
        let Ty::Nominal { args, .. } = &ty else {
            panic!("expected a nominal `List<...>`, got {ty:?}");
        };
        assert_eq!(args.len(), 2, "List<Int, 12> has two arguments");
        assert_eq!(args[0], scalar(&mut interner, "Int"));
        let Ty::Value { value, .. } = &args[1] else {
            panic!(
                "second argument should be a value argument, got {:?}",
                args[1]
            );
        };
        assert_eq!(*value, ConstValue::Int(12));
    }

    #[test]
    fn bounded_collections_differ_by_size() {
        let mut interner = Interner::new();
        let scope = list_scope(&mut interner);
        let a = lift_return_type(
            "mod M\nfn f() -> List<Int, 12> { x }\n",
            &scope,
            &mut interner,
        );
        let b = lift_return_type(
            "mod M\nfn f() -> List<Int, 13> { x }\n",
            &scope,
            &mut interner,
        );
        assert_ne!(a, b, "List<Int, 12> and List<Int, 13> are distinct types");
        assert!(!crate::assignable(&a, &b));
    }

    #[test]
    fn declared_type_wins_over_builtin_fallback() {
        // A module that declares `newtype String<size: Size>` names THAT type
        // at type position — the declaration-beats-fallback law. The lift
        // produces a parameterized nominal (not `Ty::String`, not `Unknown`),
        // and distinct size arguments are distinct types (invariant identity,
        // plan_parameters.md §3).
        let mut interner = Interner::new();
        let mut scope = list_scope(&mut interner);
        let string_sym = interner.intern("String");
        let string_id = interner.alloc_type(ck_hir::TypeData {
            name: string_sym,
            span: span(),
        });
        let size_param_sym = interner.intern("size");
        let size_sym = interner.intern("Size");
        interner.register_type_params(
            string_id,
            vec![GenericParamDecl {
                name: size_param_sym,
                kind: ParamKind::Value { ty: size_sym },
            }],
        );
        scope.insert(type_entry(string_sym, string_id)).unwrap();
        let five = lift_return_type("mod M\nfn f() -> String<5> { x }\n", &scope, &mut interner);
        let Ty::Nominal { id, args } = &five else {
            panic!("declared `String<5>` should lift to its nominal, got {five:?}");
        };
        assert_eq!(*id, string_id);
        assert!(matches!(
            args.as_slice(),
            [Ty::Value {
                value: ConstValue::Int(5),
                ..
            }]
        ));
        let eight = lift_return_type("mod M\nfn f() -> String<8> { x }\n", &scope, &mut interner);
        assert_ne!(five, eight, "String<5> and String<8> are distinct types");
        assert!(!crate::assignable(&five, &eight));
        // A module that does NOT declare `String` keeps the built-in fallback.
        let mut fresh = Interner::new();
        let fallback_scope = list_scope(&mut fresh);
        let plain = lift_return_type(
            "mod M\nfn f() -> String { x }\n",
            &fallback_scope,
            &mut fresh,
        );
        assert_eq!(plain, Ty::String);
    }

    #[test]
    fn list_literal_nominal_builds_bounded_list() {
        let mut interner = Interner::new();
        let scope = list_scope(&mut interner);
        let elem = scalar(&mut interner, "Int");
        let ty = list_literal_nominal(elem, 3, &scope, &mut interner);
        let Ty::Nominal { args, .. } = &ty else {
            panic!("expected a nominal `List<...>`, got {ty:?}");
        };
        assert_eq!(args.len(), 2, "a list literal types as `List<Elem, Bound>`");
        assert_eq!(args[0], scalar(&mut interner, "Int"));
        let Ty::Value { value, .. } = &args[1] else {
            panic!("the bound should be a value argument, got {:?}", args[1]);
        };
        assert_eq!(
            *value,
            ConstValue::Int(3),
            "the bound is the literal's length"
        );
    }

    #[test]
    fn list_literal_type_is_identical_to_annotation() {
        // The synthesized type of `[1, 2, 3]` (List<Int, 3>) must be the *same*
        // type a `List<Int, 3>` annotation lifts to — same args, including the
        // size value parameter's name + declared type — so the literal is
        // assignable into the annotated slot under invariant equality.
        let mut interner = Interner::new();
        let scope = list_scope(&mut interner);
        let elem = scalar(&mut interner, "Int");
        let from_literal = list_literal_nominal(elem, 3, &scope, &mut interner);
        let from_annotation = lift_return_type(
            "mod M\nfn f() -> List<Int, 3> { x }\n",
            &scope,
            &mut interner,
        );
        assert_eq!(
            from_literal, from_annotation,
            "literal and annotation must produce the identical `List<Int, 3>` type"
        );
        assert!(crate::assignable(&from_literal, &from_annotation));
    }

    #[test]
    fn list_literal_fail_softs_without_list_in_scope() {
        // Until the prelude/stdlib registers `List`, a list literal types to
        // `Unknown` — exactly the degradation a `List<Int, N>` annotation
        // suffers — rather than fabricating a nominal.
        let mut interner = Interner::new();
        crate::scalar::tests::register_test_leaves(&mut interner);
        let m_sym = interner.intern("M");
        let module = interner.alloc_module(ModuleData {
            name: m_sym,
            span: span(),
        });
        let scope = ModuleScope::new(module);
        let elem = scalar(&mut interner, "Int");
        let ty = list_literal_nominal(elem, 3, &scope, &mut interner);
        assert_eq!(ty, Ty::Unknown);
    }

    /// The first node of `kind` in pre-order — used to reach the `TupleType`
    /// return node the tuple fixtures below carry.
    fn first_of_kind(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
        if node.kind == kind {
            return Some(node);
        }
        node.children.iter().find_map(|c| match c {
            SyntaxChild::Node(n) => first_of_kind(n.as_ref(), kind),
            SyntaxChild::Token(_) => None,
        })
    }

    fn lift_tuple_return_type(src: &str, scope: &ModuleScope, interner: &mut Interner) -> Ty {
        let out = parse(FileId(0), lex(FileId(0), src));
        assert!(
            out.diagnostics.is_empty(),
            "parse diags: {:?}",
            out.diagnostics
        );
        let tt =
            first_of_kind(&out.tree, SyntaxKind::TupleType).expect("a TupleType in the fixture");
        let tref = TypeRef::from_node(tt).expect("TupleType is a TypeRef");
        lift_required_type_ref(tref, src, scope, interner, &[])
    }

    #[test]
    fn positional_tuple_type_lifts_to_structural_tuple() {
        let mut interner = Interner::new();
        let scope = list_scope(&mut interner);
        let ty = lift_tuple_return_type(
            "mod M\nfn f() -> (| Int, Bool |) { x }\n",
            &scope,
            &mut interner,
        );
        let expected = Ty::tuple(vec![
            scalar(&mut interner, "Int"),
            scalar(&mut interner, "Bool"),
        ]);
        assert_eq!(ty, expected);
    }

    #[test]
    fn labeled_tuple_type_lift_ignores_labels() {
        // Identity is by ordered component types, not by label — a labeled tuple
        // and its positional twin lift to the SAME `Ty::Tuple`.
        let mut interner = Interner::new();
        let scope = list_scope(&mut interner);
        let labeled = lift_tuple_return_type(
            "mod M\nfn f() -> (| a: Int, b: Bool |) { x }\n",
            &scope,
            &mut interner,
        );
        let expected = Ty::tuple(vec![
            scalar(&mut interner, "Int"),
            scalar(&mut interner, "Bool"),
        ]);
        assert_eq!(labeled, expected);
    }
}
