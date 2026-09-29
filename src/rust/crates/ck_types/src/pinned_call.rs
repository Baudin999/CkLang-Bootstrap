//! A **turbofish-pinned trait call**, `Trait::method::<Type>(…)`: the
//! implementing type is named by the pin, not by an operand. The zero-operand
//! form is the §2a actor lifecycle entry, `Actor::start::<Main::Main>()`; the
//! arg-carrying form is `Spawn::spawn::<Main::Main>(sup)`.
//!
//! The resolver leaves the trait-headed callee unresolved (a trait is not a
//! value) and this module settles it with the ONE coherence law: the pinned
//! type keys the row, the row's method is the callee, and the call is checked
//! and typed against that method's signature like any other call. The dispatch
//! is recorded where every call's is ([`TypeckResults::generic_insts`]), so
//! the driver retargets the callee through the same channel a generic call
//! rides. The trait and the method are read off the callee's path segments and
//! the pin off its turbofish, both CST nodes, never its text.
//!
//! [`TypeckResults::generic_insts`]: crate::TypeckResults

use ck_hir::{ExprId, ExprKind, Resolution};
use ck_span::Span;
use ck_syntax::{PathExpr, SyntaxKind};

use crate::check::Walker;
use crate::coherence_key::slot_key;
use crate::impl_inst::{HeadBinds, impl_dispatch};
use crate::stamp::{StampEval, StampSubst};
use crate::value_turbofish::find_node_with_span;
use crate::{Ty, turbofish::read_call_turbofish_type};

/// Type the call `callee(args…)` when `callee` is a pinned `Trait::method::<T>`
/// path, recording its dispatch. A pin with no row for `T`, or a row with no
/// such method, is **E0728** at the call. `None` for any other callee, which
/// the ordinary call path types.
pub(crate) fn synth_pinned_trait_call(
    cx: &mut Walker<'_>,
    callee: ExprId,
    args: &[ExprId],
) -> Option<Ty> {
    if !matches!(
        cx.body.expr(callee).kind,
        ExprKind::Ref(Resolution::Unresolved)
    ) {
        return None;
    }
    let span = cx.body.expr(callee).span;
    let root = cx.body_cst?;
    let path =
        find_node_with_span(root, span, SyntaxKind::PathExpr).and_then(PathExpr::from_node)?;
    let segments: Vec<_> = path.segments().collect();
    let [trait_tok, method_tok] = segments.as_slice() else {
        return None;
    };
    // The trait resolves as an impl head's does: module scope first, then the
    // project's trait roster. A head that names no trait is not this form.
    let trait_id = crate::coherence::lookup_trait(*trait_tok, cx.src, cx.scope, cx.interner)?;
    let method = cx.interner.intern(method_tok.text(cx.src));
    let pinned = read_call_turbofish_type(root, span, cx.src, cx.scope, cx.interner)?;
    // From here the callee IS a pinned trait call: every way it fails to
    // dispatch is a diagnostic, and the arguments are synthesized once, for
    // the check and for pinning the method's own binders.
    let arg_tys: Vec<Ty> = args.iter().map(|a| cx.synth(*a)).collect();
    let Some(dispatch) = pinned_dispatch(cx, (trait_id, method), &pinned, &arg_tys) else {
        if !matches!(pinned, Ty::Unknown) {
            let name = cx.interner.resolve(method).to_owned();
            cx.diagnostics
                .push(crate::diag::e0728(&name, &pinned, span, cx.interner));
        }
        cx.record_type(callee, Ty::Unknown);
        return Some(Ty::Unknown);
    };
    let sig = cx.signatures.fn_signature(dispatch.fn_id)?.clone();
    let (params, ret) = {
        let ev = StampEval::new(
            cx.coherence,
            cx.trait_methods,
            cx.signatures,
            cx.const_eval,
            cx.interner,
        );
        let subst = StampSubst::new(&sig.type_params, &dispatch.args);
        let params: Vec<Ty> = sig.params.iter().map(|p| subst.apply(p, &ev)).collect();
        (params, subst.apply(&sig.ret, &ev))
    };
    check_args(cx, (args, &arg_tys), &params, span);
    cx.record_type(callee, Ty::func(params, ret.clone()));
    cx.results.generic_insts.insert(callee, dispatch);
    Some(ret)
}

/// The dispatch a pin selects: the row `pinned` keys for `trait_id`, and its
/// method, at the impl's binders read off the pin and the method's own read
/// off the arguments (R11). `None` when the pin keys no row or the row has no
/// such method, which the caller reports (E0728).
fn pinned_dispatch(
    cx: &Walker<'_>,
    (trait_id, method): (ck_hir::TraitId, ck_hir::Symbol),
    pinned: &Ty,
    arg_tys: &[Ty],
) -> Option<crate::GenericInst> {
    let key = [slot_key(pinned)?];
    let impl_id = cx.coherence.impl_for_inputs(trait_id, &key)?;
    let head = cx.coherence.head_for(trait_id, &key)?;
    let impl_args = match head.args.first() {
        Some(first) => HeadBinds::pinned(first, pinned).args(&head.binders),
        None => Vec::new(),
    };
    impl_dispatch(
        impl_id,
        method,
        (&impl_args, arg_tys),
        cx.signatures,
        cx.interner,
    )
}

/// The arguments against the selected method's parameters: the arity first
/// (E0701), then each argument (E0702), exactly as an ordinary call checks.
fn check_args(
    cx: &mut Walker<'_>,
    (args, arg_tys): (&[ExprId], &[Ty]),
    params: &[Ty],
    callee_span: Span,
) {
    if params.len() != args.len() {
        cx.diagnostics.push(crate::diag::e0701(
            params.len(),
            args.len(),
            callee_span,
            callee_span,
        ));
        return;
    }
    crate::method_call::check_arg_types(cx, args, arg_tys, params, callee_span);
}
