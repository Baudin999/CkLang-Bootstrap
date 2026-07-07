//! `data`-constructor typing — the front-end prerequisite of the LC5 lowering
//! slice (`docs/lowering.md` §4).
//!
//! A **called** payload-variant construction (`Maybe::Some(42)`) lowers to
//! `Call { callee: Ref(Resolution::Variant), args }`. Outside callee position a
//! variant reference synthesizes its nominal record
//! ([`crate::value_turbofish::synth_variant_ref`]) — correct for the bare
//! (payload-free) value, but a non-`Fn` callee fires E0704. This module gives
//! the **callee position** its constructor type instead: a payload-bearing
//! variant in callee position synthesizes `Fn(payload…) -> ParentUnion`, so the
//! ordinary call machinery (E0701 arity / E0702 argument mismatch) types the
//! construction and the call synthesizes to the parent's lowered union.
//!
//! Synthesis-only, per the lock: the constructor type comes **from the
//! declaration** (the [`crate::PayloadTypeTable`] payload lift + the parent's
//! variant set), never from the arguments. A generic parent's params are pinned
//! by the variant turbofish (`Maybe::Some::<Int>(42)` — the `data`-variant
//! turbofish slot); with no pin the call is **E0706** per parameter (no
//! backwards inference from the payload arguments), failing soft to `Unknown`.
//!
//! A payload-**free** variant in callee position (`Maybe::None(1)`) is *not* a
//! constructor — [`synth_variant_ctor`] returns `None`, the callee synthesizes
//! its nominal as before, and E0704 still fires: a bare variant is a value, not
//! a call.

use ck_hir::{ExprId, TypeId};
use ck_syntax::TypeRef;

use crate::Ty;
use crate::check::Walker;
use crate::diag::{e0706, e0708};
use crate::lift::{expand_data_type, lift_required_type_ref};
use crate::turbofish::turbofish_type_refs;
use crate::value_turbofish::find_variant_turbofish;

/// Synthesize the constructor `Fn(payload…) -> ParentUnion` for a
/// payload-bearing variant in **callee position**. `None` when `vid` carries no
/// positional payload — the caller falls back to the ordinary reference
/// synthesis (nominal record ⇒ E0704), keeping the bare-variant path exactly
/// as it was.
///
/// A diagnosed pin failure (E0706 unpinned parent param / E0708 turbofish
/// arity) returns `Some(Ty::Unknown)`: the error is already reported, and the
/// absorbing-`Unknown` rule suppresses the E0704/E0702 cascade downstream.
pub(crate) fn synth_variant_ctor(cx: &mut Walker<'_>, vid: TypeId, callee: ExprId) -> Option<Ty> {
    if !cx.payload_types.carries_payload(vid) {
        return None;
    }
    let parent = cx.interner.variant_parent(vid)?;
    let Some(pinned) = pin_parent_args(cx, vid, parent, callee) else {
        // Pin failure already diagnosed (E0706 / E0708) — fail soft so the
        // callee absorbs and no derived E0704 / E0702 fires.
        return Some(Ty::Unknown);
    };
    let params = cx.payload_types.instantiate(vid, &pinned)?;
    let ret = expand_data_type(parent, &pinned, cx.interner)?;
    Some(Ty::func(params, ret))
}

/// The parent's type arguments at this construction site, from the variant
/// turbofish (the universal pin). A monomorphic parent needs none; a generic
/// parent with no turbofish is E0706 per parameter (synthesis-only — the
/// arguments never pin), a turbofish of the wrong arity is E0708; both
/// diagnosed cases return `None` so the constructor fails soft to `Unknown`
/// via [`synth_variant_ctor`]'s `Some(Ty::Unknown)` collapse.
fn pin_parent_args(
    cx: &mut Walker<'_>,
    vid: TypeId,
    parent: TypeId,
    callee: ExprId,
) -> Option<Vec<Ty>> {
    let callee_span = cx.body.expr(callee).span;
    let generic_count = cx.interner.generic_params(parent).len();
    let Some(turbofish_cst) = find_variant_turbofish(cx.body_cst, callee_span) else {
        if generic_count == 0 {
            return Some(Vec::new());
        }
        // No pin for a generic parent: E0706 for every parameter, anchored on
        // the constructor path. `GenericParamDecl` carries no span, so the
        // secondary anchors on the parent `data` declaration.
        let ctor = ctor_name(cx, vid, parent);
        let parent_span = cx.interner.type_data(parent).span;
        let param_names: Vec<String> = cx
            .interner
            .generic_params(parent)
            .iter()
            .map(|p| cx.interner.resolve(p.name).to_owned())
            .collect();
        for name in param_names {
            cx.diagnostics
                .push(e0706(&name, &ctor, callee_span, parent_span));
        }
        return None;
    };
    let arg_refs: Vec<TypeRef<'_>> = turbofish_type_refs(turbofish_cst).collect();
    if arg_refs.len() != generic_count {
        let parent_name = cx
            .interner
            .resolve(cx.interner.type_data(parent).name)
            .to_owned();
        let diag = e0708(
            &parent_name,
            generic_count,
            arg_refs.len(),
            turbofish_cst.span,
            cx.interner.type_data(parent).span,
        );
        cx.diagnostics.push(diag);
        return None;
    }
    Some(
        arg_refs
            .into_iter()
            .map(|tref| {
                lift_required_type_ref(tref, cx.src, cx.scope, cx.interner, cx.caller_generics)
            })
            .collect(),
    )
}

/// The constructor's display name, `Parent::Variant` — the namespaced form the
/// source spells (variants stay namespaced).
fn ctor_name(cx: &Walker<'_>, vid: TypeId, parent: TypeId) -> String {
    let parent_name = cx.interner.resolve(cx.interner.type_data(parent).name);
    let variant_name = cx
        .interner
        .data_info(parent)
        .and_then(|info| info.variants.iter().find(|v| v.type_id == vid))
        .map(|v| cx.interner.resolve(v.name));
    match variant_name {
        Some(v) => format!("{parent_name}::{v}"),
        None => parent_name.to_owned(),
    }
}
