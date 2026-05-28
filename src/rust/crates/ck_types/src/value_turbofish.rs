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
//! - **Numeric literal** — `8::<I32>` pins a literal's primitive width.
//!   A bare numeric literal still synthesizes its unlimited default
//!   (`Int` for an integer, `F64` for a float).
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

use crate::diag::e0708;
use crate::lift::{GenericParam, expand_data_type, lift_required_type_ref};
use crate::turbofish::turbofish_type_refs;
use crate::{Primitive, Ty};
use ck_hir::Lit;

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
    let parent_generic_count = interner
        .data_info(parent)
        .map_or(0, |info| info.generic_params.len());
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

/// Synthesize a numeric literal honoring any turbofish.
///
/// With no turbofish, the default is `Lit::Int → Int` (the unlimited
/// integer) or `Lit::Float → F64`. With a turbofish, lift the single
/// type-arg and check it against the literal kind: an integer turbofish
/// must name an integer primitive (`Int` / `I32` / `I64` / `U16`); a
/// float turbofish a float primitive (`F64`). A kind mismatch lifts to
/// `Unknown` so the absorbing-`Unknown` rule suppresses cascades — a
/// dedicated literal-pin diagnostic lands with a later code.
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
    let default = numeric_default(lit);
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
    if numeric_pin_matches(lit, &pinned) {
        pinned
    } else {
        Ty::Unknown
    }
}

/// The synth-default for a bare numeric literal.
fn numeric_default(lit: Lit) -> Ty {
    match lit {
        Lit::Int => Ty::Primitive(Primitive::Int),
        Lit::Float => Ty::Primitive(Primitive::F64),
        _ => unreachable!("synth_numeric_literal entered with non-numeric Lit"),
    }
}

/// Whether `pinned` is an acceptable target primitive for a literal of
/// kind `lit`. Integer literals pin to any integer-width primitive; float
/// literals to any float-width primitive.
fn numeric_pin_matches(lit: Lit, pinned: &Ty) -> bool {
    let Ty::Primitive(p) = pinned else {
        return false;
    };
    match lit {
        Lit::Int => matches!(
            p,
            Primitive::Int | Primitive::I32 | Primitive::I64 | Primitive::U16,
        ),
        Lit::Float => matches!(p, Primitive::F64),
        _ => false,
    }
}

/// Locate the `Turbofish` attached to a value-position variant `Ref` whose
/// HIR span is `ref_span`. The CST shape for `Maybe::None::<Int>` is a
/// `PathExpr` whose span equals `ref_span` and which has a final `Turbofish`
/// child.
fn find_variant_turbofish(
    body_cst: Option<&SyntaxNode>,
    ref_span: Span,
) -> Option<&SyntaxNode> {
    let root = body_cst?;
    let path = find_node_with_span(root, ref_span, SyntaxKind::PathExpr)?;
    last_child_node_of_kind(path, SyntaxKind::Turbofish)
}

/// Search `root` for the node of `kind` whose span equals `target`.
/// Subtrees whose own span does not contain `target` are pruned.
fn find_node_with_span(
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
fn last_child_node_of_kind(
    node: &SyntaxNode,
    kind: SyntaxKind,
) -> Option<&SyntaxNode> {
    node.children.iter().rev().find_map(|child| match child {
        SyntaxChild::Node(n) if n.kind == kind => Some(n.as_ref()),
        _ => None,
    })
}
