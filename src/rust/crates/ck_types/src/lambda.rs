//! Lambda synthesis — `(p: T, …) => body` types as `Fn(T, …) -> R`.
//!
//! A lambda is as self-describing as a `fn`: every parameter carries a
//! mandatory annotation (E0112 at parse), so the type is synthesized from the
//! annotations and the body, never recovered from the call it is passed to.
//! Each parameter's annotation is read off its own `LambdaParam` node, found by
//! the span the HIR carries for it, and lifted by the same `TypeRef → Ty` lift
//! a `let` annotation uses. The parameters are then typed locals, the body is
//! checked with them in scope, and the body's type is `R`. A slot that expects
//! another `Fn` refuses the lambda through the one assignability relation,
//! E0702 at the argument like any other value.

use ck_hir::{ExprId, LocalId};
use ck_span::Span;
use ck_syntax::{LambdaParam, SyntaxKind};

use crate::Ty;
use crate::check::Walker;
use crate::lift::lift_required_type_ref;
use crate::value_turbofish::find_node_with_span;

/// Synthesize a lambda's `Fn` type. A parameter whose annotation is missing
/// (already E0112) types `Unknown`, which `Ty::func` absorbs, so the lambda
/// is `Unknown` and no derived diagnostic follows. A parameter whose node
/// cannot be found is a lowering the checker cannot read: **E0771**, never a
/// silent `Unknown`.
pub(crate) fn synth_lambda(
    cx: &mut Walker<'_>,
    params: &[(LocalId, Span)],
    body: ExprId,
    span: Span,
) -> Ty {
    let mut param_tys = Vec::with_capacity(params.len());
    for &(local, param_span) in params {
        let node = cx
            .body_cst
            .and_then(|root| find_node_with_span(root, param_span, SyntaxKind::LambdaParam))
            .and_then(LambdaParam::from_node);
        let ty = if let Some(p) = node {
            p.ty().map_or(Ty::Unknown, |tref| {
                lift_required_type_ref(tref, cx.src, cx.scope, cx.interner, cx.caller_generics)
            })
        } else {
            cx.diagnostics.push(crate::diag::e0771(span, param_span));
            Ty::Unknown
        };
        cx.results.locals.insert(local, ty.clone());
        param_tys.push(ty);
    }
    let ret = cx.synth(body);
    Ty::func(param_tys, ret)
}
