//! The turbofish reader — the first instantiation source of a generic call;
//! the arguments pin what it leaves open (R11, `crate::instantiate`).
//!
//! At a generic call site, the user writes `::<T₁, T₂, …>` at the callee to
//! pin the type arguments explicitly
//! (`docs/impl/type-system/inference.md#turbofish-the-universal-explicit-pin`).
//! This module walks the call's CST, locates the `Turbofish` child of the
//! callee `PathExpr`, lifts each type-argument `TypeRef` into a `Ty`, and
//! fills the [`Instantiation`] binding map positionally.
//!
//! **E0708** fires when the turbofish arity does not match the callee's
//! generic-parameter list — primary on the `Turbofish` span, secondary on
//! the callee's `<…>` declaration. The mismatched turbofish does *not*
//! pre-fill; the arguments then pin what they reach, and the unpinned-variable
//! diagnostic (E0706) fires for every parameter still uncovered, so the user
//! sees both pieces of the picture.

use ck_diag::Diagnostic;
use ck_hir::{Body, ExprId, FnId, Interner, ModuleScope};
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeRef};

use crate::Ty;
use crate::diag::e0708;
use crate::instantiate::Instantiation;
use crate::lift::{GenericParam, lift_required_type_ref};
use crate::signature::FnSignature;

/// Read the **first type argument** of the turbofish attached to the call whose
/// callee `PathExpr` occupies `callee_span`, lifted to a [`Ty`]. `None` when the
/// callee has no turbofish (or the span names no `PathExpr`).
///
/// The FS4 driver uses this to settle each `Memory::{load,store,address_at,
/// …}::<T>` call's `T` into the codegen turbofish-width map without
/// re-running the checker: `ck_lower` cannot depend on `ck_types`, so the driver
/// reads `T` here and hands the width/Cranelift-type down. The callee span comes
/// from the Floor IR node (the projection invariant makes it equal the CST
/// `PathExpr` span, exactly as [`read_turbofish_bindings`] matches). No caller
/// generics are threaded — a floor call-site pins a concrete type.
#[must_use]
pub fn read_call_turbofish_type(
    body_cst: &SyntaxNode,
    callee_span: Span,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<Ty> {
    let path_expr = find_path_expr_with_span(body_cst, callee_span)?;
    let turbofish = first_child_node_of_kind(path_expr, SyntaxKind::Turbofish)?;
    let tref = turbofish_type_refs(turbofish).next()?;
    Some(lift_required_type_ref(tref, src, scope, interner, &[]))
}

/// The single head identifier of the **first type argument** of the turbofish
/// attached to the call whose callee `PathExpr` occupies `callee_span` — the
/// `"Region"` in `Floor::load::<Region>(…)`. `None` when the callee has no
/// turbofish, or the argument is a union / a multi-segment path.
///
/// The FS4 driver uses this as the **floor-type width fallback** beside
/// [`read_call_turbofish_type`]: a bare cross-module type name lifts to
/// `Unknown` (qualified/cross-module type-position resolution is a later
/// module-system slice), but the floor type `Memory::Region`'s WIDTH is a
/// codegen ABI fact the driver can recognize by name — the `Error`-existential
/// by-name precedent ([`crate::lift::single_type_head_name`]), pending the
/// same well-known-`TypeId` registry.
#[must_use]
pub fn read_call_turbofish_head<'a>(
    body_cst: &'a SyntaxNode,
    callee_span: Span,
    src: &'a str,
) -> Option<&'a str> {
    let path_expr = find_path_expr_with_span(body_cst, callee_span)?;
    let turbofish = first_child_node_of_kind(path_expr, SyntaxKind::Turbofish)?;
    let tref = turbofish_type_refs(turbofish).next()?;
    crate::lift::single_type_head_name(tref, src)
}

/// Fill `inst`'s binding map from a turbofish at the callee. Returns the
/// per-arg span list (unused beyond arity today, but it keeps the reader's
/// contract span-faithful for future diagnostics). An absent turbofish
/// returns an empty vec (no bindings, no diagnostic) — the unpinned E0706
/// then fires per parameter.
///
/// `body_cst` is the body's CST root — `None` for a malformed source the
/// parser already diagnosed, in which case the reader degrades to "no
/// turbofish" silently.
#[allow(clippy::too_many_arguments)]
// Reason: this is the seam where the CST reader, the instantiation map, the
// interner, the diagnostic sink, and the surrounding-fn lift context meet.
// Bundling these into a struct would duplicate the unpacking the call site
// already does.
pub(crate) fn read_turbofish_bindings(
    body: &Body,
    body_cst: Option<&SyntaxNode>,
    callee: ExprId,
    fn_id: FnId,
    sig: &FnSignature,
    src: &str,
    scope: &ModuleScope,
    caller_generics: &[GenericParam],
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
    inst: &mut Instantiation,
) -> Vec<Span> {
    let Some(turbofish_cst) = find_turbofish_for_callee(body, body_cst, callee) else {
        return Vec::new();
    };
    let arg_refs: Vec<TypeRef<'_>> = turbofish_type_refs(turbofish_cst).collect();
    if arg_refs.len() != sig.type_params.len() {
        diagnostics.push(e0708(
            interner.resolve(interner.fn_data(fn_id).name),
            sig.type_params.len(),
            arg_refs.len(),
            turbofish_cst.span,
            generic_params_decl_span(sig, fn_id, interner),
        ));
        return arg_refs.iter().map(|t| t.node().span).collect();
    }
    let mut spans: Vec<Span> = Vec::with_capacity(arg_refs.len());
    for (i, tref) in arg_refs.into_iter().enumerate() {
        let ty = lift_required_type_ref(tref, src, scope, interner, caller_generics);
        spans.push(tref.node().span);
        inst.bind(inst.fresh[i], ty);
    }
    spans
}

/// Find the `Turbofish` CST node attached to a generic call's callee
/// `PathExpr`. The search walks the body's CST: locate the `PathExpr` whose
/// span equals the callee's, then look at its children for the first
/// `Turbofish`. `None` means the call has no turbofish — or `body_cst` is
/// absent (malformed source).
fn find_turbofish_for_callee<'a>(
    body: &Body,
    body_cst: Option<&'a SyntaxNode>,
    callee: ExprId,
) -> Option<&'a SyntaxNode> {
    let callee_span = body.expr(callee).span;
    let path_expr = find_path_expr_with_span(body_cst?, callee_span)?;
    first_child_node_of_kind(path_expr, SyntaxKind::Turbofish)
}

/// The span the callee's `<…>` declaration occupies, falling back to the
/// fn's full declaration span for the E0708 secondary.
fn generic_params_decl_span(sig: &FnSignature, fn_id: FnId, interner: &Interner) -> Span {
    sig.type_params
        .first()
        .map_or_else(|| interner.fn_data(fn_id).span, |b| b.decl_span)
}

/// Search `root`'s subtree for the [`SyntaxKind::PathExpr`] whose span equals
/// `target`. Subtrees whose own span does not contain `target` are pruned —
/// the callee's span lies wholly inside the call's span by parser construction.
fn find_path_expr_with_span(root: &SyntaxNode, target: Span) -> Option<&SyntaxNode> {
    if root.kind == SyntaxKind::PathExpr && root.span == target {
        return Some(root);
    }
    if !span_contains(root.span, target) {
        return None;
    }
    for child in &root.children {
        if let SyntaxChild::Node(n) = child
            && let Some(found) = find_path_expr_with_span(n.as_ref(), target)
        {
            return Some(found);
        }
    }
    None
}

/// Whether `outer` contains `inner` byte-wise. The two spans share their
/// `FileId` because the body CST and the call's HIR span come from the same
/// body parse.
fn span_contains(outer: Span, inner: Span) -> bool {
    inner.start >= outer.start && inner.end <= outer.end
}

/// The first direct child node of `node` whose kind is `kind`.
fn first_child_node_of_kind(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    node.children.iter().find_map(|child| match child {
        SyntaxChild::Node(n) if n.kind == kind => Some(n.as_ref()),
        _ => None,
    })
}

/// Iterate the type-position children of a [`SyntaxKind::Turbofish`] node —
/// the `TypeExpr` / `UnionType` arguments inside its `GenericArgs` payload.
pub(crate) fn turbofish_type_refs(turbofish: &SyntaxNode) -> impl Iterator<Item = TypeRef<'_>> {
    debug_assert_eq!(turbofish.kind, SyntaxKind::Turbofish);
    turbofish
        .children
        .iter()
        .filter_map(|child| match child {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::GenericArgs => Some(n.as_ref()),
            _ => None,
        })
        .flat_map(|args_node| args_node.children.iter())
        .filter_map(|child| match child {
            SyntaxChild::Node(n) => TypeRef::from_node(n.as_ref()),
            SyntaxChild::Token(_) => None,
        })
}
