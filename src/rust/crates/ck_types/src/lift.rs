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

use ck_hir::{GenericParamDecl, Interner, ItemRef, ModuleScope, ParamKind, Symbol, TypeId};
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeRef};

use crate::{ConstValue, Ty, TypeVarId};

mod impl_head;
pub use impl_head::GlyphMethods;
pub(crate) use impl_head::lift_impl_head_arg;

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

/// Lift a present [`TypeRef`] into a [`Ty`]. A function type `Fn(T, U) -> R`
/// lifts via [`Ty::func`] over its lifted parameter/return types; a structural tuple `(| T, U |)`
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
    if type_ref.is_fn() {
        // The function type `Fn(T, U) -> R` lifts to `Ty::Fn` — the type that
        // already existed for a lambda / a function reference, now spellable.
        // `Ty::func` applies the absorbing-`Unknown` rule, so a malformed
        // component collapses the whole type rather than nesting an `Unknown`.
        let params: Vec<Ty> = type_ref
            .fn_param_types()
            .into_iter()
            .map(|p| lift_required_type_ref(p, src, scope, interner, generics))
            .collect();
        let ret = type_ref.fn_return_type().map_or(Ty::Unknown, |r| {
            lift_required_type_ref(r, src, scope, interner, generics)
        });
        return Ty::func(params, ret);
    }
    if type_ref.is_tuple() {
        // The two tuple spellings of `plan_values_02.md` §2a split HERE by label
        // presence: `(| Int, String |)` is the UNNAMED positional `Ty::Tuple`;
        // `(| position: u8, size: usize |)` is the NAMED, sealed `Ty::NamedTuple`
        // whose components are addressed by name. The label-preserving CST
        // accessor drives the choice — any label present means a named tuple.
        let labeled = type_ref.tuple_labeled_components();
        let has_label = labeled.iter().any(|(label, _)| label.is_some());
        if has_label {
            // Named tuple: intern each label and lift its component type. A
            // MIXED shape (some components labeled, some not — the parser's
            // per-component optional label allows it) is an unruled, unreachable
            // corner (§2a describes only the all-named form); rather than invent
            // a diagnostic for it, an unlabeled slot interns the EMPTY symbol —
            // an unaddressable component (a `.field` read always carries a
            // non-empty name, so it resolves Missing/E0718). Honest degradation,
            // no new surface.
            let empty = interner.intern("");
            let components: Vec<(Symbol, Ty)> = labeled
                .into_iter()
                .map(|(label, tref)| {
                    let name = label.map_or(empty, |tok| interner.intern(tok.text(src)));
                    let ty = lift_required_type_ref(tref, src, scope, interner, generics);
                    (name, ty)
                })
                .collect();
            return Ty::named_tuple(components);
        }
        // Unnamed positional tuple — identity is by the ordered component types.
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

/// A `Parent::Variant` type path where `Parent` is a `data` type resolves to
/// the VARIANT's own nominal — "a variant is a record, and you can refer to a
/// variant by its full path anywhere a type is expected" (docs/types.md).
/// Selection is by the parent's own variant set (the `data_info` roster),
/// never a name probe. Checked before the roster fallback so a variant never
/// mis-resolves to a like-named top-level nominal.
fn resolve_variant_type_path(
    scope: &ModuleScope,
    interner: &Interner,
    head_sym: Symbol,
    last: Symbol,
) -> Option<TypeId> {
    let parent = match scope.lookup(head_sym).map(|e| e.item) {
        Some(ItemRef::Type(id)) => Some(id),
        _ => interner.nominal_id(head_sym),
    }?;
    let info = interner.data_info(parent)?;
    info.variants
        .iter()
        .find(|v| v.name == last)
        .map(|v| v.type_id)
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
        // A qualified `Mod::Type` type path naming a declared nominal in
        // another module (`Counter::Counter` — the §2a actor record, or any
        // cross-module record the referencing scope cannot reach) lifts
        // through the project-global nominal roster
        // ([`Interner::nominal_id`]) — the same cross-unit fallback
        // `lift_scope_head` uses for a bare head. Name-keyed (the roster is
        // first-declaration-wins), no type arguments (a qualified generic
        // head fail-softs). Every other qualified type path
        // (`Net::Tcp::Socket`) is the wider type-position resolution slice,
        // not TY2's — `Unknown`, so the body types vacuously.
        let generic_args = first_node_of_kind(node, SyntaxKind::GenericArgs);
        if segments.len() == 2 && generic_args.is_none() {
            let head_sym = interner.intern(segments[0]);
            let last = interner.intern(segments[1]);
            if let Some(vid) = resolve_variant_type_path(scope, interner, head_sym, last) {
                return Ty::nominal(vid, Vec::new());
            }
            // The MODULE-QUALIFIED roster row first (`Mod::Type`, registered
            // at N1 beside the bare name): a bare-leaf collision across units
            // (`Model::Address` vs the floor's `Address`) must resolve to the
            // module the path names, never first-declaration-wins on the leaf.
            let qualified = interner.intern(&format!("{}::{}", segments[0], segments[1]));
            if let Some(id) = interner.nominal_id(qualified) {
                return Ty::nominal(id, Vec::new());
            }
            if let Some(id) = interner.nominal_id(last) {
                return Ty::nominal(id, Vec::new());
            }
        }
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

    // `String` / `EmptyString` need no by-name fallback here: they are ordinary
    // root-stdlib declarations, resolved above by `lift_scope_head` through the
    // project-global nominal roster — a provider unit that never imports `Types`
    // still reaches the one canonical `TypeId` the declaring unit allocated
    // (`plan_values_02.md` §5). The old `well_known_value_type` name-match probe
    // was a dead duplicate of that path and is gone.

    // The two remaining `Ty`-level built-ins, as fallbacks only. Neither
    // accepts generic arguments.
    match builtin_ty(head) {
        Some(_) if generic_args.is_some() => Ty::Unknown,
        Some(ty) => ty,
        None => Ty::Unknown,
    }
}

/// Lift a bare type **name** (no generic arguments) to a [`Ty`] — the coercion
/// turbofish's local-scalar target read off a path segment (`x::u8`,
/// `plan_values_02.md` §1b). The parser leaves `x::u8` a two-segment path
/// (uniform with `Mod::member`, disambiguated at resolution by the head), so the
/// coercion target lives in a segment token rather than a `TypeExpr` node; this
/// runs the SAME head-resolution order [`lift_type_expr`] takes with
/// `generic_args = None`, so `x::u8` and a `u8` annotation lift to the identical
/// leaf. A name that resolves to nothing is [`Ty::Unknown`] (the caller reports
/// the honest E0739, exactly as the `::<T>` form does).
#[must_use]
pub(crate) fn lift_type_name(
    head: &str,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Ty {
    if let Some(var) = lookup_generic_param(head, interner, generics) {
        return Ty::Var(var);
    }
    if let Some(ty) = well_known_scalar_ty(head, interner) {
        return ty;
    }
    if let Some(ty) = lift_scope_head(head, None, src, scope, interner, generics) {
        return ty;
    }
    builtin_ty(head).unwrap_or(Ty::Unknown)
}

/// Lift a type-position head that names a module-scope item, or a type declared
/// in another unit: a declared **actor** lifts to the manifest actor-reference
/// type, a declared type to its nominal (with a `data` head expanding to its
/// variant union). The local module scope is consulted first; a full miss falls
/// back to the project-global nominal roster ([`Interner::nominal_id`]), so a
/// cross-unit type reference (`Region`, declared in the floor) resolves to the
/// one canonical `TypeId` the declaring unit allocated. Split out of
/// [`lift_type_expr`] so that dispatcher stays under the R4 function cap.
///
/// Returns `None` when the head names no type — a same-module non-type entry (a
/// `fn` / `const` sharing the flat namespace), or a name no unit declared — so
/// the caller can fall through to the residual built-ins.
fn lift_scope_head(
    head: &str,
    generic_args: Option<&SyntaxNode>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Option<Ty> {
    // Nominal lookup: the head names a top-level type in the current module,
    // else a type declared in another unit (the project-global nominal roster).
    let sym = interner.intern(head);
    let type_id = match scope.lookup(sym).map(|e| e.item) {
        Some(ItemRef::Type(id)) => id,
        // A same-module non-type entry (a `fn` / `const` sharing the flat
        // namespace) names that item, not a like-named foreign type — fall
        // through to the caller's residual built-ins (pre-roster behavior).
        Some(_) => return None,
        // The head names nothing in THIS module: resolve it against the
        // project-global nominal roster — a type declared in another unit (the
        // floor's `record Region`) resolves to its one canonical `TypeId`, so a
        // signature/body in a referencing unit interns the SAME nominal the
        // declaring unit did. The cross-unit generalization of the well-known
        // `String` id fallback (`plan_values_02.md` §5), consulted only after
        // the local scope miss so a same-module declaration always wins.
        None => interner.nominal_id(sym)?,
    };
    Some(nominal_ty_of(
        type_id,
        generic_args,
        src,
        scope,
        interner,
        generics,
    ))
}

/// Resolve a type `id` (already found in scope or the nominal roster) to its
/// [`Ty`]: pin its generic arguments, then expand a `data` head to its variant
/// union or return the plain nominal. Shared by the scope hit and the cross-unit
/// roster fallback in [`lift_scope_head`], so the two paths produce identical
/// types and neither function exceeds the R4 line cap.
fn nominal_ty_of(
    type_id: ck_hir::TypeId,
    generic_args: Option<&SyntaxNode>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    generics: GenericParamMap<'_>,
) -> Ty {
    let args: Vec<Ty> = match generic_args {
        Some(args_node) => lift_generic_args(args_node, type_id, src, scope, interner, generics),
        // A bare head resolves BY ARITY (the same-name-by-arity law, root
        // `Types.ck` locked rule): a paired `type N = N<literal-args>` alias
        // makes bare `N` lift to `N<literal-args>` — same `TypeId`, same args
        // as the explicit spelling. No pair registered → no args (the
        // pre-existing fail-soft for a bare parameterized head).
        None => arity_default_args(type_id, scope, interner),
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

/// The two remaining `Ty`-level built-ins, consulted only as a **fallback
/// after** the module-scope lookup (a declared type always wins): the unit type
/// and the `Nothing` stack-termination marker. `String` / `EmptyString` are no
/// longer here — they are ordinary `Types.ck` declarations (`newtype
/// String<size>` / `newtype EmptyString`) resolved through module scope like
/// any other nominal (`plan_values_02.md` §4a/§5 — the debt-#3 collapse).
fn builtin_ty(name: &str) -> Option<Ty> {
    Some(match name {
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
pub(crate) fn lift_generic_args(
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
                // A value parameter filled by a bare variant name (`Money<USD>`)
                // is a concrete tag, not a type argument (`value_slot_tag`).
                if let Some(tag) =
                    value_slot_tag(n.as_ref(), params.get(slot), src, scope, interner)
                {
                    args.push(tag);
                    slot += 1;
                } else if let Some(tref) = TypeRef::from_node(n.as_ref()) {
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

/// The nominal type of `id` at its **bare-name default bound** — the type a
/// bare `N` reference lifts to, built with [`arity_default_args`] (the paired
/// `type N = N<literal-args>` alias, e.g. bare `String` → `String<64>`). Used by
/// [`crate::newtype_ctor`] to type a constructor call `N(r)`'s result as the
/// same nominal a bare `N` annotation would: `let s: String = String(r)` binds
/// with no coercion. A `data` head is NOT expanded here (a constructor targets a
/// concrete newtype, never a variant union).
pub(crate) fn nominal_default_ty(
    id: ck_hir::TypeId,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Ty {
    Ty::nominal(id, arity_default_args(id, scope, interner))
}

/// The bare-name instantiation of a type with a registered
/// same-name-by-arity default (`type N = N<literal-args>` declared beside a
/// parameterized `N` — root `Types.ck` locked rule, owner 2026-07-11). Each
/// stored literal builds its slot's [`Ty::Value`] through the SAME
/// [`value_param_binding`] the explicit `N<literal-args>` spelling takes in
/// [`lift_generic_args`], so bare `N` and `N<literal-args>` produce the
/// identical type — alias transparency, not a wrapper. Empty when no default
/// is registered.
fn arity_default_args(
    head: ck_hir::TypeId,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Vec<Ty> {
    let Some(values) = interner.arity_default(head) else {
        return Vec::new();
    };
    let values: Vec<u64> = values.to_vec();
    let params: Vec<GenericParamDecl> = interner.generic_params(head).to_vec();
    values
        .into_iter()
        .enumerate()
        .map(|(slot, value)| {
            let (name, ty) = value_param_binding(params.get(slot), scope, interner);
            Ty::Value {
                name,
                ty: Box::new(ty),
                value: ConstValue::Int(value),
            }
        })
        .collect()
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

/// The concrete-**tag** [`Ty::Value`] for a value slot filled by a nullary
/// `data` variant naming a value of the parameter's declared type — the
/// `Money<USD>` case (`plan_parameters.md` §0, `plan_coherence.md` §1b).
///
/// A value parameter (`currency: Currency`) may be pinned not only by a literal
/// (`String<5>`) but by a **concrete tag**: a bare variant of the parameter's
/// declared `data` union (`USD`, a nullary variant of `Currency`). The variant's
/// own [`TypeId`] is the value's identity, so `Money<USD>` and `Money<EUR>` carry
/// distinct [`ConstValue::Tag`]s — the discriminant that makes them distinct
/// types and distinct coherence rows.
///
/// Returns `None` (deferring to the ordinary type-argument lift) unless: `param`
/// is a value parameter, its declared type resolves to a `data` type, and `node`
/// is a path naming a **nullary** variant of that type — either **bare** (`USD`)
/// or **qualified** by the declared type (`Currency::USD`). The resolution is
/// scoped to the parameter's declared type — no cross-`data` variant search, so
/// it is unambiguous; a qualified head that names a *different* type is not a tag.
pub(crate) fn value_slot_tag(
    node: &SyntaxNode,
    param: Option<&GenericParamDecl>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<Ty> {
    let (name, decl_ty) = value_param_binding(param, scope, interner);
    let Ty::Nominal { id: parent, .. } = decl_ty else {
        return None;
    };
    // Only a `Name` / `Parent::Name` path (no generic arguments) can name a tag.
    if node.kind != SyntaxKind::TypeExpr
        || first_node_of_kind(node, SyntaxKind::GenericArgs).is_some()
    {
        return None;
    }
    let path = first_node_of_kind(node, SyntaxKind::TypePath)?;
    let segments = type_path_segments(path, src);
    // Bare `USD`, or `Currency::USD` qualified by the parameter's declared type.
    let tag_name = match segments.as_slice() {
        [tag] => *tag,
        [head, tag] if *head == interner.resolve(interner.type_data(parent).name) => *tag,
        _ => return None,
    };
    let tag_sym = interner.intern(tag_name);
    let vid = interner
        .data_info(parent)?
        .variants
        .iter()
        .find(|v| v.name == tag_sym && v.payload_arity == 0)
        .map(|v| v.type_id)?;
    Some(Ty::Value {
        name,
        ty: Box::new(decl_ty),
        value: ConstValue::Tag(vid),
    })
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

/// Build the `String<N>` nominal a string literal synthesizes to — the text
/// analogue of [`list_literal_nominal`]. Looks up the declared `String`
/// `newtype` in module scope (the sanctioned literal→type binding, retired in
/// the literals slice) and pins its `size` bound through the SAME
/// [`value_param_binding`] path a `String<N>` annotation takes, so a literal's
/// synthesized type is **identical** to the annotated one. Returns
/// [`Ty::Unknown`] (fail-soft) when no `String` type is in scope.
pub(crate) fn string_literal_nominal(
    bound: u64,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Ty {
    // Use the **well-known** `String` id (the resolver's one canonical binding),
    // not a per-module `scope.lookup`: a stdlib type collected under several
    // module views can carry distinct `TypeId`s, and every `String` reference —
    // literal, annotation, `+`-concat recognition, ABI — must agree on the ONE
    // id (`plan_values_02.md` §5). Fail-soft to `Unknown` until the roster loads.
    let Some(string_id) = interner.string_id() else {
        return Ty::Unknown;
    };
    // The `String` head's params are `<size: Size>`; the size value parameter
    // is the sole (first) slot. Reuse `value_param_binding` so the synthesized
    // `Ty::Value` carries the same name + declared type the annotation path
    // produces — identity, not just an equal `ConstValue`.
    let params: Vec<GenericParamDecl> = interner.generic_params(string_id).to_vec();
    let (name, ty) = value_param_binding(params.first(), scope, interner);
    Ty::nominal(
        string_id,
        vec![Ty::Value {
            name,
            ty: Box::new(ty),
            value: ConstValue::Int(bound),
        }],
    )
}

/// Build the `EmptyString` nominal the `""` literal synthesizes to — the
/// two-word descriptor `newtype`, with no generic parameter (`plan_values_02.md`
/// §2a; the bound `String<N>` carries is a capacity `EmptyString` has no use for). Uses the well-known
/// `EmptyString` id (the one canonical binding, as [`string_literal_nominal`]
/// does). Fail-soft to [`Ty::Unknown`] until the roster loads.
pub(crate) fn empty_string_nominal(_scope: &ModuleScope, interner: &mut Interner) -> Ty {
    interner
        .empty_string_id()
        .map_or(Ty::Unknown, |id| Ty::nominal(id, Vec::new()))
}

/// The unannotated string/collection bound — the smallest power of two
/// `≥ measure`, floor `2` (`plan_values_02.md` §2). One generic function of the
/// measure, shared by the list-literal and string-literal synthesis paths.
#[must_use]
pub(crate) fn bucket(measure: u64) -> u64 {
    measure.next_power_of_two().max(2)
}

/// Whether `ty` is specifically a non-empty `String<N>` (NOT `EmptyString`) —
/// the id-keyed test for the `Panic::raise` hint's "hint must be non-empty"
/// rule (`docs/types.md` — the `String` / `EmptyString` split).
#[must_use]
pub fn is_string_ty(ty: &Ty, interner: &Interner) -> bool {
    matches!(ty, Ty::Nominal { id, .. } if interner.string_id() == Some(*id))
}

/// Whether `ty` is specifically `EmptyString` (the `""` split member) — the
/// narrowing recognizer's id-keyed test.
#[must_use]
pub fn is_empty_string_ty(ty: &Ty, interner: &Interner) -> bool {
    matches!(ty, Ty::Nominal { id, .. } if interner.empty_string_id() == Some(*id))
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
mod tests;
