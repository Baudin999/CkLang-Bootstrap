//! `data`-constructor typing — the front-end prerequisite of the LC5 lowering
//! slice (`docs/lowering.md` §4).
//!
//! A **called** payload-variant construction (`Maybe::Some(42)`) lowers to
//! `Call { callee: Ref(Resolution::Variant), args }`. Outside callee position a
//! variant reference synthesizes its nominal record
//! ([`crate::value_turbofish::synth_variant_ref`]) — correct for the bare
//! (payload-free) value, but a non-`Fn` callee fires E0704. This module types
//! the **call** instead: a payload-bearing variant in callee position is the
//! constructor `Fn(payload…) -> ParentUnion`, checked (E0701 arity / E0702
//! argument mismatch) like any call, and the call synthesizes to the parent's
//! lowered union.
//!
//! A generic parent's parameters are pinned as a generic `fn`'s are: by the
//! variant turbofish first (`Maybe::Some::<Int>(42)`, the `data`-variant
//! turbofish slot), then by the arguments, one direction (R11,
//! `redesign_lists.md`; `crate::instantiate::pins_from_arguments`):
//! `Maybe::Some(42)` pins `T = Int` from the payload. A parameter nothing pins
//! (`Maybe::None` names no payload) is **E0706**, failing soft to `Unknown`.
//! Each argument is synthesized once.
//!
//! A payload-**free** variant in callee position (`Maybe::None(1)`) is *not* a
//! constructor — [`synth_variant_call`] returns `None`, the callee synthesizes
//! its nominal as before, and E0704 still fires: a bare variant is a value, not
//! a call.

use ck_hir::{ExprId, ExprKind, Resolution, TypeId};
use ck_syntax::TypeRef;

use crate::check::Walker;
use crate::diag::{e0701, e0706, e0708};
use crate::lift::lift_required_type_ref;
use crate::turbofish::turbofish_type_refs;
use crate::value_turbofish::find_variant_turbofish;
use crate::{Ty, TypeVarId};

/// Type the call `callee(args…)` when `callee` names a payload-bearing variant,
/// recording the constructor type on the callee. `None` for any other callee,
/// which the ordinary call path types (a payload-free variant included, which
/// is a value and draws E0704 there).
pub(crate) fn synth_variant_call(
    cx: &mut Walker<'_>,
    callee: ExprId,
    args: &[ExprId],
    call_span: ck_span::Span,
) -> Option<Ty> {
    let ExprKind::Ref(Resolution::Variant(vid)) = cx.body.expr(callee).kind else {
        return None;
    };
    if !cx.payload_types.carries_payload(vid) {
        return None;
    }
    let parent = cx.interner.variant_parent(vid)?;
    let turbofish = turbofish_pins(cx, parent, callee);
    let arg_tys: Vec<Ty> = args.iter().map(|a| cx.synth(*a)).collect();
    let pinned = match turbofish {
        Pins::Written(pinned) => Some(pinned),
        Pins::Refused => None,
        Pins::Absent => pin_from_arguments(cx, (vid, parent), callee, &arg_tys),
    };
    let Some(pinned) = pinned else {
        // A pin failure is already diagnosed (E0706 / E0708): the call fails
        // soft, so no derived E0702 fires.
        cx.record_type(callee, Ty::Unknown);
        return Some(Ty::Unknown);
    };
    let params = cx.payload_types.instantiate(vid, &pinned)?;
    let ret = Ty::nominal(vid, pinned);
    cx.record_type(callee, Ty::func(params.clone(), ret.clone()));
    let secondary = cx.callee_secondary_span(callee);
    if params.len() != args.len() {
        cx.diagnostics
            .push(e0701(params.len(), args.len(), call_span, secondary));
        return Some(ret);
    }
    crate::method_call::check_arg_types(cx, args, &arg_tys, &params, secondary);
    Some(ret)
}

/// What the variant turbofish says about the parent's parameters.
enum Pins {
    /// The turbofish pins every parameter (none needed for a monomorphic
    /// parent).
    Written(Vec<Ty>),
    /// A turbofish of the wrong arity: E0708, already pushed.
    Refused,
    /// No turbofish on a generic parent: the arguments pin.
    Absent,
}

/// Read the variant turbofish (the universal pin) against the parent's
/// parameter count.
fn turbofish_pins(cx: &mut Walker<'_>, parent: TypeId, callee: ExprId) -> Pins {
    let callee_span = cx.body.expr(callee).span;
    let generic_count = cx.interner.generic_params(parent).len();
    let Some(turbofish_cst) = find_variant_turbofish(cx.body_cst, callee_span) else {
        return if generic_count == 0 {
            Pins::Written(Vec::new())
        } else {
            Pins::Absent
        };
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
        return Pins::Refused;
    }
    Pins::Written(
        arg_refs
            .into_iter()
            .map(|tref| {
                lift_required_type_ref(tref, cx.src, cx.scope, cx.interner, cx.caller_generics)
            })
            .collect(),
    )
}

/// Pin the parent's parameters from the arguments: each payload type, with
/// the parent's i-th parameter instantiated as a fresh variable of this
/// walker, is matched against its argument's type. The fresh variables are
/// the open ones by identity, never by number: an argument may carry the
/// caller's own `Var`s, whose numbers the payload table's positional ones
/// would alias. E0706 for each parameter no argument reaches, anchored on the
/// constructor path; `None` if any.
fn pin_from_arguments(
    cx: &mut Walker<'_>,
    (vid, parent): (TypeId, TypeId),
    callee: ExprId,
    arg_tys: &[Ty],
) -> Option<Vec<Ty>> {
    let count = cx.interner.generic_params(parent).len();
    let positional: Vec<Ty> = (0..count)
        .map(|_| {
            let v = TypeVarId(cx.next_var);
            cx.next_var += 1;
            Ty::Var(v)
        })
        .collect();
    let templates = cx.payload_types.instantiate(vid, &positional)?;
    let open = |v: TypeVarId| positional.contains(&Ty::Var(v));
    let pins = crate::instantiate::pins_from_arguments(&templates, arg_tys, &open);
    let pinned: Vec<Option<Ty>> = positional
        .iter()
        .map(|p| {
            let Ty::Var(v) = p else { return None };
            pins.iter().find(|(b, _)| b == v).map(|(_, t)| t.clone())
        })
        .collect();
    if pinned.iter().all(Option::is_some) {
        return Some(pinned.into_iter().flatten().collect());
    }
    // `GenericParamDecl` carries no span, so the secondary anchors on the
    // parent `data` declaration.
    let ctor = ctor_name(cx, vid, parent);
    let callee_span = cx.body.expr(callee).span;
    let parent_span = cx.interner.type_data(parent).span;
    let unpinned: Vec<String> = cx
        .interner
        .generic_params(parent)
        .iter()
        .zip(&pinned)
        .filter(|(_, p)| p.is_none())
        .map(|(g, _)| cx.interner.resolve(g.name).to_owned())
        .collect();
    for name in unpinned {
        cx.diagnostics
            .push(e0706(&name, &ctor, callee_span, parent_span));
    }
    None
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
