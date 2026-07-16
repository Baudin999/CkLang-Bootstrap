//! Value-site turbofish — TY3's universal-pin reader for the **non-call**
//! sites named in
//! [inference.md · turbofish](../../../../docs/impl/type-system/inference.md#turbofish-the-universal-explicit-pin).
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
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeRef};

use crate::ConstValue;
use crate::diag::{e0708, e0713, e0714, e0715, e0739};
use crate::lift::{
    GenericParam, bucket, empty_string_nominal, expand_data_type, lift_required_type_ref,
    list_literal_nominal, parse_int_literal, single_type_head_name, string_literal_nominal,
};
use crate::turbofish::turbofish_type_refs;
use crate::{Ty, scalar};
use ck_hir::Lit;

/// Synthesize a `[ … ]` list literal to a `List<Elem, Bound>` nominal.
///
/// Element type and bound follow the locked rule from
/// [syntax.md#collection-literals](../../../../docs/syntax.md#collection-literals):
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
pub(crate) fn synth_list_literal(
    elem_tys: &[Ty],
    elem_spans: &[Span],
    list_span: Span,
    body_cst: Option<&SyntaxNode>,
    src: &str,
    scope: &ModuleScope,
    caller_generics: &[GenericParam],
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    let turbofish = body_cst
        .and_then(|root| find_node_with_span(root, list_span, SyntaxKind::ListExpr))
        .and_then(|list| last_child_node_of_kind(list, SyntaxKind::Turbofish));

    // Element type: a pinned `::<Elem, …>` wins; else the first element's type.
    let pinned_elem = turbofish.and_then(|tf| {
        turbofish_type_refs(tf)
            .next()
            .map(|tref| lift_required_type_ref(tref, src, scope, interner, caller_generics))
    });
    let elem_ty = match (pinned_elem, elem_tys.first()) {
        (Some(pinned), _) => pinned,
        (None, Some(first)) => first.clone(),
        (None, None) => {
            // Bare `[]` — nothing to synthesize the element type or bound from.
            diagnostics.push(e0713(list_span));
            return Ty::Unknown;
        }
    };

    // Every element must be assignable to the element type (homogeneity).
    for (ty, span) in elem_tys.iter().zip(elem_spans) {
        if !crate::assignable(ty, &elem_ty) {
            diagnostics.push(e0714(ty, &elem_ty, *span, interner));
        }
    }

    // Bound: a pinned size argument wins; else the literal's length. A pinned
    // bound smaller than the element count is an over-capacity error (E0715),
    // reported on the literal; the type still carries the pinned bound.
    let pinned_bound = turbofish.and_then(|tf| list_turbofish_bound(tf, src));
    let bound = match pinned_bound {
        Some(bound) => {
            if elem_tys.len() as u64 > bound {
                diagnostics.push(e0715(elem_tys.len(), bound, list_span));
            }
            bound
        }
        None => crate::lift::bucket(elem_tys.len() as u64),
    };

    list_literal_nominal(elem_ty, bound, scope, interner)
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
    let Some(turbofish) = find_variant_turbofish(body_cst, ref_span) else {
        return local_ty;
    };
    // Only a scalar (float, integer, or Char) value carries a width/repr
    // conversion; any other local with a turbofish keeps its declared type.
    let (from_float, from_intlike) = (
        scalar::is_float_scalar(&local_ty, interner),
        scalar::is_intlike(&local_ty, interner),
    );
    if !from_float && !from_intlike {
        return local_ty;
    }
    let arg_refs: Vec<TypeRef<'_>> = turbofish_type_refs(turbofish).collect();
    if arg_refs.len() != 1 {
        diagnostics.push(e0708(
            "<value>",
            1,
            arg_refs.len(),
            turbofish.span,
            ref_span,
        ));
        return local_ty;
    }
    let pinned = lift_required_type_ref(arg_refs[0], src, scope, interner, caller_generics);
    match &pinned {
        // A4: float→float width conversion. B1: int→int width conversion. B3
        // (§3c): the **integral** class — the integer widths AND `Char` —
        // converts within itself (explicit `Char↔u32`/`Int`, a distinct-leaf
        // repr change / identity). The reference types as the pinned target
        // leaf (the converted value). Class membership is the pinned type's
        // repr ([`crate::scalar`]), never a name.
        p if from_float && scalar::is_float_scalar(p, interner) => pinned.clone(),
        p if from_intlike && scalar::is_intlike(p, interner) => pinned.clone(),
        // A4c defect #2: a pin that resolves to **no type** (`Ty::Unknown` — a
        // stale uppercase `::<f32>`, a typo, an out-of-scope name) is an honest
        // error, never a silent fall-back to the local's own width. A resolvable
        // pin in the *other* class (a float pin on an integral local, or an
        // integral pin on a float local — e.g. a `Char`/`u32`↔float pin, out of
        // scope), a generic `::<T>` (`Ty::Var`), or a nominal `::<Region>`
        // (`Ty::Nominal`) is outside a same-class conversion and keeps the
        // local's declared type unchanged (the `_` arm below).
        Ty::Unknown => {
            let name = crate::lift::single_type_head_name(arg_refs[0], src).unwrap_or("<type>");
            diagnostics.push(e0739(name, turbofish.span));
            Ty::Unknown
        }
        _ => local_ty,
    }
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
/// literal to the float family; cross-class int↔float has no machine op and
/// lifts to `Unknown` so the absorbing-`Unknown` rule suppresses cascades.
#[allow(clippy::too_many_arguments)]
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
    let Some(turbofish_cst) = last_child_node_of_kind(lit_node, SyntaxKind::Turbofish) else {
        return default;
    };
    let arg_refs: Vec<TypeRef<'_>> = turbofish_type_refs(turbofish_cst).collect();
    if arg_refs.len() != 1 {
        diagnostics.push(e0708(
            "<numeric literal>",
            1,
            arg_refs.len(),
            turbofish_cst.span,
            lit_span,
        ));
        return default;
    }
    let pinned = lift_required_type_ref(arg_refs[0], src, scope, interner, caller_generics);
    if numeric_pin_matches(lit, &pinned, interner) {
        pinned
    } else {
        Ty::Unknown
    }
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
/// OWNED DEBT (values V4): the surface spelled here is the `::<T>` turbofish
/// (the form numerics use, `8::<i32>`), NOT the letter-led `x::Name<…>` of
/// `plan_values_02.md` §1b. The §1b letter-form coercion surface is unimplemented
/// language-wide (it parses for no type — `[]::List<Int,4>` fails too); the corpus
/// is spelled `::<T>` meanwhile. Owner: §1b-surface reconciliation (escalated
/// 2026-07-16; likely entangled with the `x::Name` vs `Mod::f` path ambiguity).
#[allow(clippy::too_many_arguments)]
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
    let turbofish = body_cst
        .and_then(|b| find_node_with_span(b, lit_span, SyntaxKind::Literal))
        .and_then(|lit| last_child_node_of_kind(lit, SyntaxKind::Turbofish));
    let Some(turbofish_cst) = turbofish else {
        return string_default(content_bytes, is_empty, scope, interner);
    };
    let arg_refs: Vec<TypeRef<'_>> = turbofish_type_refs(turbofish_cst).collect();
    if arg_refs.len() != 1 {
        diagnostics.push(e0708(
            "<string literal>",
            1,
            arg_refs.len(),
            turbofish_cst.span,
            lit_span,
        ));
        return string_default(content_bytes, is_empty, scope, interner);
    }
    let target = lift_required_type_ref(arg_refs[0], src, scope, interner, caller_generics);
    // A `String<N>` target (by the well-known id): coerce when the measure fits.
    if let Ty::Nominal { id, args } = &target
        && interner.string_id() == Some(*id)
        && let Some(bound) = string_bound(args)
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
    let name = single_type_head_name(arg_refs[0], src).unwrap_or("<type>");
    diagnostics.push(e0739(name, turbofish_cst.span));
    Ty::Unknown
}

/// The bare `String` bound `N` from a `String<N>` nominal's args (its sole
/// `Ty::Value` slot), if present.
fn string_bound(args: &[Ty]) -> Option<u64> {
    args.iter().find_map(|a| match a {
        Ty::Value {
            value: ConstValue::Int(n),
            ..
        } => Some(*n),
        _ => None,
    })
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
