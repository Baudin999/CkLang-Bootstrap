//! Value-site turbofish — TY3's universal-pin reader for the **non-call**
//! sites named in
//! inference.md · turbofish.
//!
//! The reader at a generic call site lives in [`crate::turbofish`]. The
//! pieces here handle the other two sites TY3 ships:
//!
//! - **Variant reference** — `Maybe::None::<Int>` pins the parent type's
//!   generic parameters and the synthesis lifts to the parent's lowered
//!   union (`Maybe::Some<Int> or Maybe::None`). Load-bearing when the
//!   receiving slot is itself generic-open; the bare reference would
//!   otherwise trigger E0706 downstream.
//! - **Numeric literal** — `8::<i32>` is the coercion surface on a literal:
//!   the node's result type is the target (the coerced value), the const
//!   still lowers at its intrinsic width. A bare numeric literal
//!   synthesizes its self-type (`Int` for an integer, `F64` for a float).
//!
//! Each site reads its `::<T,…>` off the body CST (`find_*_turbofish`),
//! lifts every type argument through [`crate::lift::lift_required_type_ref`]
//! against the surrounding fn's generic-param map, and either expands a
//! `data` parent into its lowered union ([`crate::lift::expand_data_type`])
//! or returns the pinned primitive. The diagnostic on arity mismatch is
//! **E0708**, shared with the call-site reader for a single template.

use ck_diag::Diagnostic;
use ck_hir::{Interner, ModuleScope, TypeId};
use ck_span::Span;
use ck_syntax::{NameToken, PathExpr, SyntaxChild, SyntaxKind, SyntaxNode, TypeRef};

use crate::coerce::LiteralElement;
use crate::diag::{e0702, e0708, e0713, e0714, e0715, e0739, e0747};
use crate::lift::{
    GenericParam, bucket, empty_string_nominal, expand_data_type, lift_required_type_ref,
    lift_type_name, list_literal_nominal, parse_int_literal, single_type_head_name,
    string_literal_nominal,
};
use crate::turbofish::turbofish_type_refs;
use crate::{Ty, scalar};
use ck_hir::Lit;

/// Synthesize a `[ … ]` list literal to a `List<Elem, Bound>` nominal.
///
/// Element type and bound follow the locked rule from
/// syntax.md#collection-literals:
/// a turbofish (`::<Elem>` or `::<Elem, Bound>`) pins them; otherwise the
/// element type is synthesized from the first element and the bound is the
/// literal's length. The diagnostics are:
///
/// - **E0713** — a bare empty literal (`[]`): no element to synthesize from and
///   no pinned bound, so the pin is mandatory.
/// - **E0714** — an element whose type is not assignable to the element type
///   (lists are homogeneous; `List<T, N>` carries one `T`).
/// - **E0715** — more elements than a pinned bound allows (designed-in
///   over-capacity rejection, per bounded collections).
///
/// `elem_tys` / `elem_spans` are the already-synthesized element types and
/// their source spans (the caller walks the elements for totality before
/// delegating here). The result fail-softs to `Ty::Unknown` when no `List`
/// type is in scope — see [`list_literal_nominal`].
#[allow(clippy::too_many_arguments)]
// Reason: every §1b synthesis surface threads the same lift context — the CST
// root, source, scope, caller generics, interner, and diagnostic sink — plus
// its own value facts; bundling them would only move the unpacking inward.
pub(crate) fn synth_list_literal(
    elements: &[LiteralElement],
    list_span: Span,
    body_cst: Option<&SyntaxNode>,
    src: &str,
    scope: &ModuleScope,
    caller_generics: &[GenericParam],
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    let list_node =
        body_cst.and_then(|root| find_node_with_span(root, list_span, SyntaxKind::ListExpr));

    // Letter-led COERCION surface `[]::List<Int, N>` / `[1, 2, 3]::List<Int, N>`
    // (§1b): the empty former coerces into a bound-`N` list, and a populated
    // former re-bounds — reshaping the value, so it is spelled with the letter
    // form and fit-gated one-way (a 3-list fits a 12-list; never the reverse).
    // The `::<Elem, Bound>` SPECIALIZATION form below (`[]::<Int>`) is untouched.
    if let Some(target_ref) = list_node.and_then(coercion_target_ref) {
        return synth_list_coercion(
            elements,
            target_ref,
            src,
            scope,
            caller_generics,
            interner,
            diagnostics,
        );
    }

    let turbofish = list_node.and_then(|list| last_child_node_of_kind(list, SyntaxKind::Turbofish));

    // Element type: a pinned `::<Elem, …>` wins; else the first element's type.
    let pinned_elem = turbofish.and_then(|tf| {
        turbofish_type_refs(tf)
            .next()
            .map(|tref| lift_required_type_ref(tref, src, scope, interner, caller_generics))
    });
    let elem_ty = match (pinned_elem, elements.first()) {
        (Some(pinned), _) => pinned,
        (None, Some(first)) => first.ty.clone(),
        (None, None) => {
            // Bare `[]` — nothing to synthesize the element type or bound from.
            diagnostics.push(e0713(list_span));
            return Ty::Unknown;
        }
    };

    // Every element must be assignable to the element type (homogeneity).
    for element in elements {
        if !crate::assignable(&element.ty, &elem_ty) {
            diagnostics.push(e0714(&element.ty, &elem_ty, element.span, interner));
        }
    }

    // Bound: a pinned size argument wins; else the literal's length. A pinned
    // bound smaller than the element count is an over-capacity error (E0715),
    // reported on the literal; the type still carries the pinned bound.
    let pinned_bound = turbofish.and_then(|tf| list_turbofish_bound(tf, src));
    let bound = match pinned_bound {
        Some(bound) => {
            if elements.len() as u64 > bound {
                diagnostics.push(e0715(elements.len(), bound, list_span));
            }
            bound
        }
        None => crate::lift::bucket(elements.len() as u64),
    };

    list_literal_nominal(elem_ty, bound, scope, interner)
}

/// Coerce a list literal into a written `List<Elem, N>` target, the
/// letter-led coercion surface `[…]::List<Elem, N>` (§1b). Lifts the target and
/// hands the elements to the ONE element-wise law the `let` slot also rides
/// ([`crate::coerce::coerce_list_literal`], owner rulings 2026-09-29), so
/// `[1, 2, 3, 4]::List<byte, 4>` is accepted exactly when
/// `let xs: List<byte, 4> = [1, 2, 3, 4]` is, and refused with the same codes.
/// A non-nominal target is a stale / wrong-class coercion (E0739, `Unknown`
/// absorbs the cascade).
fn synth_list_coercion(
    elements: &[LiteralElement],
    target_ref: TypeRef<'_>,
    src: &str,
    scope: &ModuleScope,
    caller_generics: &[GenericParam],
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    let target = lift_required_type_ref(target_ref, src, scope, interner, caller_generics);
    if !matches!(target, Ty::Nominal { .. }) {
        let name = single_type_head_name(target_ref, src).unwrap_or("<type>");
        diagnostics.push(e0739(name, target_ref.node().span));
        return Ty::Unknown;
    }
    crate::coerce::coerce_list_literal(
        elements,
        &target,
        target_ref.node().span,
        interner,
        diagnostics,
    )
}

/// The coercion target [`TypeRef`] inside a `CoercionTarget` child of `node` —
/// the letter-led coercion surface `<value>::Type` (§1b) attached to a
/// value-primary node (a `Literal` or `ListExpr`). `None` when the node carries
/// no coercion target (a bare literal, or the specialization `::<…>` form).
fn coercion_target_ref(node: &SyntaxNode) -> Option<TypeRef<'_>> {
    let target = last_child_node_of_kind(node, SyntaxKind::CoercionTarget)?;
    target.children.iter().find_map(|c| match c {
        SyntaxChild::Node(n) => TypeRef::from_node(n.as_ref()),
        SyntaxChild::Token(_) => None,
    })
}

/// The size bound pinned by a list-literal turbofish's value argument — the
/// `12` in `::<Int, 12>`. `None` when the turbofish carries only an element
/// type (`::<Int>`), so the caller falls back to the literal's length.
fn list_turbofish_bound(turbofish: &SyntaxNode, src: &str) -> Option<u64> {
    let args = last_child_node_of_kind(turbofish, SyntaxKind::GenericArgs)?;
    args.children.iter().find_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit => Some(parse_int_literal(
            &src[t.span.start.to_usize()..t.span.end.to_usize()],
        )),
        _ => None,
    })
}

/// Synthesize a value-position variant reference. Returns the variant's
/// **non-generic** nominal record when the reference is bare
/// (`Maybe::None`); when a turbofish is attached (`Maybe::None::<Int>`),
/// pin the parent type's generic params and expand the parent into its
/// lowered union. E0708 fires on a turbofish arity mismatch.
#[allow(clippy::too_many_arguments)]
// Reason: the same shared §1b lift context as `synth_list_literal`.
pub(crate) fn synth_variant_ref(
    vid: TypeId,
    ref_span: Span,
    body_cst: Option<&SyntaxNode>,
    src: &str,
    scope: &ModuleScope,
    caller_generics: &[GenericParam],
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    let Some(turbofish_cst) = find_variant_turbofish(body_cst, ref_span) else {
        return Ty::nominal(vid, Vec::new());
    };
    // The variant's turbofish pins the parent's generic params, not the
    // variant's own. An interner missing the parent is a defensive fail-soft
    // — the resolver should always have registered it.
    let Some(parent) = interner.variant_parent(vid) else {
        return Ty::nominal(vid, Vec::new());
    };
    let parent_generic_count = interner.generic_params(parent).len();
    let arg_refs: Vec<TypeRef<'_>> = turbofish_type_refs(turbofish_cst).collect();
    if arg_refs.len() != parent_generic_count {
        let parent_name = interner.resolve(interner.type_data(parent).name).to_owned();
        diagnostics.push(e0708(
            &parent_name,
            parent_generic_count,
            arg_refs.len(),
            turbofish_cst.span,
            interner.type_data(parent).span,
        ));
        return Ty::nominal(vid, Vec::new());
    }
    let pinned: Vec<Ty> = arg_refs
        .into_iter()
        .map(|tref| lift_required_type_ref(tref, src, scope, interner, caller_generics))
        .collect();
    expand_data_type(parent, &pinned, interner).unwrap_or_else(|| Ty::nominal(vid, Vec::new()))
}

/// Synthesize a value-position **local** reference, honoring a value turbofish
/// that pins a **scalar width conversion** — a **float** conversion (`i::<f32>`
/// — A4, `plan_values.md` §3a) or an **integer** one (`a::<u8>`, `b::<Int>` —
/// B1, §3b). A bare local reference (no turbofish) synthesizes its declared type
/// unchanged. A turbofish on a **float** local pins a float target width; on an
/// **integer** local it pins an integer target width: the reference synthesizes
/// as the pinned primitive (the converted value's type), so a
/// `let j: f32 = i::<f32>` or a `let c: Int = b::<Int>` ties. B3 (§3c) folds
/// `Char` into the **integral** conversion class (the integer widths plus
/// `Char`), so an explicit `Char↔u32`/`Int` pin (`c::<u32>`, `n::<Char>`) is a
/// same-class repr change / identity. A conversion stays **within a class** — a
/// turbofish naming a **resolvable** type in the *other* class (a float pin on an
/// integral local, or vice-versa), a generic `::<T>`, or a nominal `::<Region>`
/// leaves the local's type unchanged (a cross float↔integral conversion is out of
/// scope; `_` arm). A pin that resolves
/// to **no type** is an honest **E0739** (A4c), never a silent fall-back to the
/// local's own width. The target width is the universal pin, never a
/// `match type_name`: membership lives on the leaf repr
/// ([`crate::scalar::is_float_scalar`] / [`crate::scalar::is_intlike`]).
/// E0708 fires on a turbofish arity other than one.
#[allow(clippy::too_many_arguments)]
// Reason: the same shared §1b lift context as `synth_list_literal`.
pub(crate) fn synth_local_ref(
    local_ty: Ty,
    ref_span: Span,
    body_cst: Option<&SyntaxNode>,
    src: &str,
    scope: &ModuleScope,
    caller_generics: &[GenericParam],
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    let Some(root) = body_cst else {
        return local_ty;
    };
    let Some(path_node) = find_node_with_span(root, ref_span, SyntaxKind::PathExpr) else {
        return local_ty;
    };
    // Only a scalar (float, integer, or Char) value carries a width/repr
    // conversion; any other local keeps its declared type.
    let (from_float, from_intlike) = (
        scalar::is_float_scalar(&local_ty, interner),
        scalar::is_intlike(&local_ty, interner),
    );

    // Letter-led COERCION `x::u8` (§1b): the target lives in a trailing path
    // segment. The parser leaves `x::u8` a two-segment path (uniform with a
    // `Mod::member` access); resolve recorded the local HEAD, disambiguating
    // this as a coercion. The target reaching HERE is always a bare name: an
    // ARGUMENT-carrying target (`x::String<128>`) is not a path segment at all
    // — `Grammar.ckx`'s `coercion_tail` sends it to the general postfix
    // surface ([`synth_coercion`]), the same node `(x)::String<128>` builds.
    if let Some(target) = coercion_target_segment(path_node, src) {
        let (name, span) = target;
        let pinned = lift_type_name(name, src, scope, interner, caller_generics);
        if scalar::leaf_repr_of(&local_ty, interner).is_none() {
            // A non-scalar local carries no WIDTH conversion — but §1.4 has a
            // second clause, and a bounded container is what it governs: the
            // bound-only re-bound `x::String` (§5's identity retype, zero
            // instructions). Both clauses live behind their own single law
            // (`crate::coerce` / `coerce_scalar_into`), and a pair neither
            // governs comes back unchanged.
            return coerce_nonscalar_into(
                local_ty,
                &pinned,
                (ref_span, span),
                interner,
                diagnostics,
            );
        }
        // The §1.4 same-class scalar coercion, applied through the ONE law
        // (`coerce_scalar_into`) the general postfix surface (`(e)::u8`) also
        // rides — never a per-surface reimplementation.
        return coerce_scalar_into(
            local_ty,
            &pinned,
            (name, span),
            ref_span,
            interner,
            diagnostics,
        );
    }

    // A `::<…>` SPECIALIZATION turbofish on a scalar local is ill-formed (§1b):
    // a scalar has no open generic to fill — the letter coercion `x::u16` is
    // meant. E0747. A non-scalar local keeps its declared type unchanged (a
    // genuine open generic a later slice may specialize).
    if (from_float || from_intlike)
        && let Some(turbofish) = last_child_node_of_kind(path_node, SyntaxKind::Turbofish)
    {
        diagnostics.push(e0747("a scalar local", "n::u16", turbofish.span));
    }
    local_ty
}

/// Apply the §1.4 **same-class scalar coercion** to a source scalar `from_ty`
/// and an already-lifted target `target` — the ONE coercion law both the
/// local-path surface (`x::u8`) and the general postfix surface (`(e)::u8`,
/// [`synth_coercion`]) ride, so no expression kind carries its own rule.
/// A float→float or integral-class (integer widths AND `Char`) target is the
/// coerced value's type; an unresolvable target (`Unknown`) is an honest
/// **E0739**; a scalar target in another class (`(one())::f64`,
/// `(half())::Int`, `(one())::Bool`) is **E0702** at `value_span`, the refusal
/// the `let` slot gives the same crossing ([`scalar::crosses_class`]): an
/// integer becomes a float through `Convert`, never a coercion. Membership
/// lives on the leaf repr ([`crate::scalar`]), never a type name.
fn coerce_scalar_into(
    from_ty: Ty,
    target: &Ty,
    (target_name, target_span): (&str, Span),
    value_span: Span,
    interner: &Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    match target {
        p if scalar::same_class(&from_ty, p, interner) => p.clone(),
        Ty::Unknown => {
            diagnostics.push(e0739(target_name, target_span));
            Ty::Unknown
        }
        // A scalar of another class has no operation the `::` performs. Until
        // 2026-09-29 this arm kept the source type in silence, so `(one())::f64`
        // was an `Int` wearing a float's name.
        p if scalar::leaf_repr_of(p, interner).is_some()
            && scalar::crosses_class(&from_ty, p, interner) =>
        {
            diagnostics.push(e0702(&from_ty, p, value_span, target_span, interner));
            Ty::Unknown
        }
        // A resolvable NON-SCALAR target (`String`, a `record`, `Region`, a list)
        // is a cross-class coercion the floor has no machine op for — REFUSED
        // (values_02 §3). This is the hole that let `state.index::String` type as
        // `u8` and miscompile: a scalar cannot coerce to `String` (render with
        // `Show::show`). A `Ty::Var` (a generic parameter) is exempt: it names no
        // concrete class to refuse. `leaf_repr_of` is `Some` for exactly the
        // scalar leaves.
        p if !matches!(p, Ty::Var(_)) && scalar::leaf_repr_of(p, interner).is_none() => {
            diagnostics.push(e0739(target_name, target_span));
            Ty::Unknown
        }
        _ => from_ty,
    }
}

/// Coerce a NON-SCALAR receiver: a record crosses into no other type, and
/// nothing crosses into a record (**E0702** at the value, the refusal the
/// `let` slot and the argument boundary give the same pair,
/// [`scalar::crosses_class`]); anything else is §1.4's container clause
/// ([`crate::coerce::coerce_container_into`]). `(make_b())::RecordA` used to
/// keep `RecordB` under `RecordA`'s name.
fn coerce_nonscalar_into(
    source: Ty,
    target: &Ty,
    (value_span, target_span): (Span, Span),
    interner: &Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    let is_record = |ty: &Ty| matches!(ty, Ty::Nominal { id, .. } if interner.is_record(*id));
    if (is_record(&source) || is_record(target))
        && !crate::assignable(&source, target)
        && scalar::crosses_class(&source, target, interner)
    {
        diagnostics.push(e0702(&source, target, value_span, target_span, interner));
        return Ty::Unknown;
    }
    crate::coerce::coerce_container_into(source, target, target_span, interner, diagnostics)
}

/// Synthesize a general postfix coercion `value::Type` (`plan_values_02.md`
/// §1b) — the letter-led surface folded onto any value that is *not* a literal
/// or list (those read their target off their own CST child). `value_ty` is the
/// already-synthesized receiver type; the written target is read off the
/// [`SyntaxKind::CoercionExpr`] CST node at `coerce_span` (the same span-keyed
/// reader the inline surfaces use) and the §1.4 law applied through the ONE
/// [`coerce_scalar_into`]. A non-scalar receiver carries no width conversion and
/// keeps its type (the §5 container re-bound is future library code, not a
/// compiler coercion); an `Unknown` receiver absorbs (no cascade).
#[allow(clippy::too_many_arguments)]
// Reason: the same shared §1b lift context as `synth_list_literal`.
pub(crate) fn synth_coercion(
    value_ty: Ty,
    coerce_span: Span,
    body_cst: Option<&SyntaxNode>,
    src: &str,
    scope: &ModuleScope,
    caller_generics: &[GenericParam],
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    let Some(root) = body_cst else {
        return value_ty;
    };
    let Some(node) = find_node_with_span(root, coerce_span, SyntaxKind::CoercionExpr) else {
        return value_ty;
    };
    let Some(target_ref) = coercion_target_ref(node) else {
        return value_ty;
    };
    let target = lift_required_type_ref(target_ref, src, scope, interner, caller_generics);
    // Only a scalar receiver carries a width/repr conversion; a bounded
    // container carries §1.4's OTHER clause instead — the bound-only re-bound,
    // which is §5's identity retype and costs nothing to lower. A receiver that
    // is neither keeps its type, exactly as before. Every scalar leaf, `Bool`
    // included, rides the scalar law, so `(true)::Int` crosses a class (E0702).
    if scalar::leaf_repr_of(&value_ty, interner).is_none() {
        return coerce_nonscalar_into(
            value_ty,
            &target,
            (coerce_span, target_ref.node().span),
            interner,
            diagnostics,
        );
    }
    let name = single_type_head_name(target_ref, src).unwrap_or("<type>");
    coerce_scalar_into(
        value_ty,
        &target,
        (name, target_ref.node().span),
        coerce_span,
        interner,
        diagnostics,
    )
}

/// The coercion target of a local reference's path — the trailing segment name
/// and its span in `x::u8` (`plan_values_02.md` §1b). `None` for a bare local
/// (`x`, a single segment) or the specialization form (`x::<T>`, whose type
/// arguments are not `Ident` segment children). The target is the LAST segment:
/// the coercion target reaching a PATH is a bare scalar / alias name, because
/// an argument-carrying one (`x::String<128>`) is not a path at all —
/// `Grammar.ckx`'s `coercion_tail` folds it as a `CoercionExpr`
/// ([`synth_coercion`]) instead.
fn coercion_target_segment<'a>(path_node: &'a SyntaxNode, src: &'a str) -> Option<(&'a str, Span)> {
    let path = PathExpr::from_node(path_node)?;
    let segs: Vec<NameToken> = path.segments().collect();
    if segs.len() < 2 {
        return None;
    }
    let last = segs.last()?;
    Some((
        &src[last.span.start.to_usize()..last.span.end.to_usize()],
        last.span,
    ))
}

/// Synthesize a numeric literal honoring any turbofish.
///
/// With no turbofish, the literal self-types (`plan_values_02.md` §1.1):
/// `Lit::Int → Int`, `Lit::Float → F64`. With a turbofish, the node is the
/// **coercion surface** `e::T` (§1b): its result type is the named target —
/// that is the coerced value's type, not a retype of the literal, whose const
/// still lowers at its intrinsic width and rides lowering's one `coerce`
/// (Cranelift constant-folds the wrap, so `21::<u8>` is one `iconst.i8`).
/// The target must be same-class ([`numeric_pin_matches`]): an int literal
/// coerces to the integer-repr scalars (`Char`/`bit` included), a float
/// literal to the float family; a cross-class target (`7::f64`) is E0702, the
/// scalar law's refusal ([`coerce_scalar_into`]), and the literal lifts to
/// `Unknown` so the absorbing-`Unknown` rule suppresses cascades.
#[allow(clippy::too_many_arguments)]
// Reason: the same shared §1b lift context as `synth_list_literal`.
pub(crate) fn synth_numeric_literal(
    lit: Lit,
    lit_span: Span,
    body_cst: Option<&SyntaxNode>,
    src: &str,
    scope: &ModuleScope,
    caller_generics: &[GenericParam],
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    let default = numeric_default(lit, interner);
    let Some(body_cst) = body_cst else {
        return default;
    };
    let Some(lit_node) = find_node_with_span(body_cst, lit_span, SyntaxKind::Literal) else {
        return default;
    };
    // Letter-led COERCION surface `8::i32` (§1b): the target is a
    // `CoercionTarget` child. Lift it and coerce when it is a same-class leaf.
    if let Some(target_ref) = coercion_target_ref(lit_node) {
        let pinned = lift_required_type_ref(target_ref, src, scope, interner, caller_generics);
        if numeric_pin_matches(lit, &pinned, interner) {
            return pinned;
        }
        // Not this literal's class: the one scalar law says why (`7::f64` is
        // E0702, `7::Nope` E0739), and the literal absorbs as `Unknown`.
        let name = single_type_head_name(target_ref, src).unwrap_or("<type>");
        let target = (name, target_ref.node().span);
        coerce_scalar_into(default, &pinned, target, lit_span, interner, diagnostics);
        return Ty::Unknown;
    }
    // A `::<…>` SPECIALIZATION turbofish on a non-generic literal is ill-formed
    // (§1b): a bare `8` has no open generic to fill — the letter coercion `8::T`
    // is meant. E0747.
    if let Some(turbofish_cst) = last_child_node_of_kind(lit_node, SyntaxKind::Turbofish) {
        diagnostics.push(e0747("a numeric literal", "8::i32", turbofish_cst.span));
    }
    default
}

/// Synthesize a string literal honoring any coercion turbofish (values V4).
///
/// With no turbofish the literal self-types (`plan_values_02.md` §1.1/§2): `""`
/// → `EmptyString`, `"hello"` → `String<bucket(byte_len)>`. With a
/// `::<String<N>>` turbofish it is the **coercion surface** `e::<T>` (§1b/§1.4):
/// the string coerces into the bounded target when its byte measure **fits**
/// (`content_bytes ≤ N`, the exact-measure gate — the same §1.4 law the list
/// literal's `E0715` enforces), so a literal crosses a strict `fn` boundary
/// declaring `String<N>` by identity. Over-measure is `E0715` (absence of a
/// total operation, not a range check); a non-`String` target is `E0739`. The
/// empty former coerces too (`""::<String<N>>`, §2a — `0 ≤ N`).
///
/// The letter-led `"hi"::String<N>` form reads its target off the trailing
/// `CoercionTarget` child, the SAME reader every §1b coercion surface uses — the
/// literal (`8::i32`), the list (`[1,2,3]::List<Int,12>`), and the general
/// postfix expression ([`synth_coercion`], `(a + b)::usize`).
#[allow(clippy::too_many_arguments)]
// Reason: the same shared §1b lift context as `synth_list_literal`.
pub(crate) fn synth_string_literal(
    content_bytes: u64,
    is_empty: bool,
    lit_span: Span,
    body_cst: Option<&SyntaxNode>,
    src: &str,
    scope: &ModuleScope,
    caller_generics: &[GenericParam],
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    let lit_node = body_cst.and_then(|b| find_node_with_span(b, lit_span, SyntaxKind::Literal));
    let Some(lit_node) = lit_node else {
        return string_default(content_bytes, is_empty, scope, interner);
    };
    // Letter-led COERCION surface `"hi"::String` (§1b/§1.4): the target is a
    // `CoercionTarget` child. A bare alias is legal because `String` IS
    // `String<64>` (the alias carries its bound).
    let Some(target_ref) = coercion_target_ref(lit_node) else {
        // A `::<…>` SPECIALIZATION turbofish on a string literal is ill-formed
        // (§1b): a `String` literal has no open generic to fill — the letter
        // coercion `"hi"::String` is meant. E0747.
        if let Some(turbofish_cst) = last_child_node_of_kind(lit_node, SyntaxKind::Turbofish) {
            diagnostics.push(e0747(
                "a string literal",
                "\"hi\"::String",
                turbofish_cst.span,
            ));
        }
        return string_default(content_bytes, is_empty, scope, interner);
    };
    let target = lift_required_type_ref(target_ref, src, scope, interner, caller_generics);
    // A `String<N>` target (by the well-known id): coerce when the measure fits.
    if let Ty::Nominal { id, args } = &target
        && interner.string_id() == Some(*id)
        && let Some(bound) = crate::coerce::container_bound(args)
    {
        return if content_bytes <= bound {
            target
        } else {
            diagnostics.push(e0715(
                usize::try_from(content_bytes).unwrap_or(usize::MAX),
                bound,
                lit_span,
            ));
            Ty::Unknown
        };
    }
    // Not a `String<N>` target — a stale / wrong-class coercion (`Unknown`
    // absorbs the cascade, exactly as the numeric pin does).
    let name = single_type_head_name(target_ref, src).unwrap_or("<type>");
    diagnostics.push(e0739(name, target_ref.node().span));
    Ty::Unknown
}

/// The self-type of a bare (turbofish-free) string literal: `EmptyString` for
/// `""`, else `String<bucket(byte_len)>` (`plan_values_02.md` §2).
fn string_default(
    content_bytes: u64,
    is_empty: bool,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Ty {
    if is_empty {
        empty_string_nominal(scope, interner)
    } else {
        string_literal_nominal(bucket(content_bytes), scope, interner)
    }
}

/// The synth-default for a bare numeric literal: the declared default-int
/// leaf (`i64` — what `Int` aliases) or default-float leaf (`f64`), resolved
/// through the well-known registry ([`crate::scalar`]).
fn numeric_default(lit: Lit, interner: &Interner) -> Ty {
    match lit {
        Lit::Int => scalar::default_int_ty(interner),
        Lit::Float => scalar::default_float_ty(interner),
        _ => unreachable!("synth_numeric_literal entered with non-numeric Lit"),
    }
}

/// Whether `pinned` is a coercible target leaf for a literal of kind `lit` —
/// a **same-class** coercion (§1.4: total machine op or type error; int↔float
/// has no `ireduce`). Membership lives **on the leaf repr**
/// ([`crate::scalar::accepts_int_literal`] / the float family), so a new
/// scalar width is a `Floor.ck` declaration, never a Rust edit.
fn numeric_pin_matches(lit: Lit, pinned: &Ty, interner: &Interner) -> bool {
    match lit {
        Lit::Int => scalar::accepts_int_literal(pinned, interner),
        Lit::Float => scalar::is_float_scalar(pinned, interner),
        _ => false,
    }
}

/// Locate the `Turbofish` attached to a value-position variant `Ref` whose
/// HIR span is `ref_span`. The CST shape for `Maybe::None::<Int>` is a
/// `PathExpr` whose span equals `ref_span` and which has a final `Turbofish`
/// child. Shared with the constructor-typing reader ([`crate::variant_ctor`]),
/// whose callee `Ref` has the same `PathExpr` shape.
pub(crate) fn find_variant_turbofish(
    body_cst: Option<&SyntaxNode>,
    ref_span: Span,
) -> Option<&SyntaxNode> {
    let root = body_cst?;
    let path = find_node_with_span(root, ref_span, SyntaxKind::PathExpr)?;
    last_child_node_of_kind(path, SyntaxKind::Turbofish)
}

/// Search `root` for the node of `kind` whose span equals `target`.
/// Subtrees whose own span does not contain `target` are pruned. Shared with
/// the body walker's [`let`-annotation reader](crate::check) (TY6), which
/// finds a `LetStmt` CST node by its lowered `Stmt.span`.
pub(crate) fn find_node_with_span(
    root: &SyntaxNode,
    target: Span,
    kind: SyntaxKind,
) -> Option<&SyntaxNode> {
    if root.kind == kind && root.span == target {
        return Some(root);
    }
    if target.start < root.span.start || target.end > root.span.end {
        return None;
    }
    for child in &root.children {
        if let SyntaxChild::Node(n) = child
            && let Some(found) = find_node_with_span(n.as_ref(), target, kind)
        {
            return Some(found);
        }
    }
    None
}

/// The **last** direct child node of `node` whose kind is `kind`. For
/// the value-site grammar a turbofish appears at most once at the end of
/// its parent, so "last" and "any" coincide; the search is robust against
/// a future grammar extension that allows turbofish at a non-final
/// position.
fn last_child_node_of_kind(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    node.children.iter().rev().find_map(|child| match child {
        SyntaxChild::Node(n) if n.kind == kind => Some(n.as_ref()),
        _ => None,
    })
}
