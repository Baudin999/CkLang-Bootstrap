//! TY8 — typing the `Panic::raise` transport.
//!
//! `Panic::raise(payload, hint)` (and the `(payload, hint, cause)` overload) is
//! the explicit raise: it **breaks the actor's stack** and never returns to its
//! caller, so its result type is [`Ty::Nothing`], the
//! [stack-termination marker](../../../../docs/impl/type-system/type-representation.md#the-ty-representation).
//! `Nothing` is [`assignable`](crate::assignable) to any surface (case 3), which
//! is what lets a `match` arm ending in `Panic::raise` type-check uniformly with
//! arms that produce a value — no special case at the surface
//! (`docs/impl/type-system/TY8-or-surface-and-panic-payloads.md`, goal 4).
//!
//! **Recognition is by name** — effect `Panic`, operation `raise` — mirroring
//! the way the resolver pre-registers the `Assert::*` ops
//! ([`ck_resolve::BuiltinAssert`]). Effect-operation *signatures* are not lifted
//! yet (the [signature pass](crate::signature) defers `OpId`), so the walker
//! cannot route a `Panic::raise` call through the ordinary `Fn`-typed call path;
//! this thin recognizer supplies the one property TY8 needs (the `Nothing`
//! result) plus the hint check below. Replace with a lifted op signature once
//! the stdlib pass interns effect-op types.
//!
//! The **hint** (the second positional argument in both overloads) must be a
//! non-empty [`Ty::String`]: a literal `""` synthesizes [`Ty::EmptyString`],
//! which is not assignable to `String`, so the empty-hint case falls out as the
//! ordinary argument-mismatch [E0702](crate::diag::e0702) — the locked
//! "hint must be non-empty" rule with no code of its own.

use ck_hir::{ExprId, ExprKind, Interner, OpId, Resolution};

use crate::check::Walker;
use crate::diag::e0702;
use crate::{Ty, assignable};

/// Whether `op` is the `Panic::raise` operation — recognized by its operation
/// name (`raise`) and its enclosing effect's name (`Panic`).
pub(crate) fn is_raise_op(interner: &Interner, op: OpId) -> bool {
    let data = *interner.op_data(op);
    interner.resolve(data.name) == "raise"
        && interner.resolve(interner.effect_data(data.effect).name) == "Panic"
}

/// Whether `callee` is a reference to the `Panic::raise` operation. The walker
/// consults this at the top of its call path to divert to [`synth_panic_raise`].
pub(crate) fn callee_is_raise(cx: &Walker<'_>, callee: ExprId) -> bool {
    matches!(
        cx.body.expr(callee).kind,
        ExprKind::Ref(Resolution::Op(op)) if is_raise_op(cx.interner, op)
    )
}

/// Type a `Panic::raise(…)` call: synthesize the callee and every argument for
/// side-table totality, check the hint argument is a non-empty `String`, and
/// return [`Ty::Nothing`].
pub(crate) fn synth_panic_raise(cx: &mut Walker<'_>, callee: ExprId, args: &[ExprId]) -> Ty {
    // Record the op-reference's type (the fail-soft `Unknown`) so the side-table
    // stays total, then synth every argument for its own totality + side effects.
    cx.synth(callee);
    let arg_tys: Vec<Ty> = args.iter().map(|&a| cx.synth(a)).collect();

    // The hint is the second positional argument in both `raise` overloads. A
    // call that does not reach it (wrong arity) is left to a later op-signature
    // slice; here the hint check applies only when the slot is present.
    if let (Some(hint), Some(hint_ty)) = (args.get(1), arg_tys.get(1))
        && !assignable(hint_ty, &Ty::String)
    {
        let primary = cx.body.expr(*hint).span;
        let secondary = raise_op_span(cx, callee);
        cx.diagnostics
            .push(e0702(hint_ty, &Ty::String, primary, secondary, cx.interner));
    }

    Ty::Nothing
}

/// The declaration span of the `raise` operation `callee` references — the
/// secondary "parameter declared here" target for the hint E0702.
fn raise_op_span(cx: &Walker<'_>, callee: ExprId) -> ck_span::Span {
    if let ExprKind::Ref(Resolution::Op(op)) = cx.body.expr(callee).kind {
        cx.interner.op_data(op).span
    } else {
        cx.body.expr(callee).span
    }
}
