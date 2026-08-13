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
//! **Recognition is by name** — effect `Panic`, operation `raise` — the same
//! shape [`crate::narrow`] recognizes `Assert::guard` with, and sound for the
//! same reason: N2 makes effect names project-globally unique (E0501), so at
//! most one effect in a closure is named `Panic`.
//! Effect-operation *signatures* are not lifted
//! yet (the [signature pass](crate::signature) defers `OpId`), so the walker
//! cannot route a `Panic::raise` call through the ordinary `Fn`-typed call path;
//! this thin recognizer supplies the one property TY8 needs (the `Nothing`
//! result) plus the hint check below. Replace with a lifted op signature once
//! the stdlib pass interns effect-op types.
//!
//! The **hint** (the second positional argument in both overloads) must be a
//! non-empty `String<N>`: a literal `""` synthesizes the `EmptyString` nominal,
//! which the hint check rejects (recognized by the well-known id, never a name),
//! so the empty-hint case falls out as the ordinary argument-mismatch
//! [E0702](crate::diag::e0702) — the locked "hint must be non-empty" rule with
//! no code of its own.

use ck_hir::{ExprId, ExprKind, Interner, OpId, Resolution, TypeId};

use crate::check::Walker;
use crate::check_util::ERROR_NAME;
use crate::diag::e0702;
use crate::{ExistentialKind, Ty};

/// The `String` target the hint diagnostic names (renders `String`). Built bare
/// from the well-known id (no bound — it is a display-only target, never an
/// assignability operand); `Ty::Unknown` when the roster is unloaded (fail-soft,
/// paired with the `Unknown` guard at the call site so no spurious error fires).
fn string_target(interner: &Interner) -> Ty {
    interner
        .string_id()
        .map_or(Ty::Unknown, |id| Ty::nominal(id, Vec::new()))
}

/// Whether `op` is the `Panic::raise` operation — recognized by its operation
/// name (`raise`) and its enclosing effect's name (`Panic`).
#[must_use]
pub fn is_raise_op(interner: &Interner, op: OpId) -> bool {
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

    // The payload (first positional argument) must **compose `Error`** — every
    // raised value is an error value (`docs/decisions/decisions-error-and-type-model.md` §0;
    // LC10's sliver). The relation is the same one the cause slot verifies
    // (`cause_is_error` — existential / `composes Error` / union-of-such;
    // `Unknown` and `Nothing` stay fail-soft).
    if let (Some(payload), Some(payload_ty)) = (args.first(), arg_tys.first())
        && !cause_is_error(cx, payload_ty)
    {
        let primary = cx.body.expr(*payload).span;
        let secondary = raise_op_span(cx, callee);
        cx.diagnostics.push(e0702(
            payload_ty,
            &Ty::Existential(ExistentialKind::Error),
            primary,
            secondary,
            cx.interner,
        ));
    }

    // The hint is the second positional argument in both `raise` overloads. A
    // call that does not reach it (wrong arity) is left to a later op-signature
    // slice; here the hint check applies only when the slot is present.
    if let (Some(hint), Some(hint_ty)) = (args.get(1), arg_tys.get(1))
        && !matches!(hint_ty, Ty::Unknown)
        && !crate::lift::is_string_ty(hint_ty, cx.interner)
    {
        // The hint must be a NON-EMPTY `String<N>`: an `EmptyString` (`""`) is
        // rejected here — the "hint must be non-empty" rule (`docs/types.md`,
        // the `String`/`EmptyString` split) — as is any non-string. `Unknown`
        // stays fail-soft. Recognized by the well-known id, never by name.
        let expected = string_target(cx.interner);
        let primary = cx.body.expr(*hint).span;
        let secondary = raise_op_span(cx, callee);
        cx.diagnostics
            .push(e0702(hint_ty, &expected, primary, secondary, cx.interner));
    }

    // The cause — the third positional argument of the `raise<T, C>` overload —
    // is the closed `Error` existential: another `Error` value flows in by
    // identity, and a concrete type composing `Error` *packs* into it. This is
    // the one sanctioned existential-pack site (the interner is in hand to verify
    // the `composes Error` relation), never a general `assignable` rule.
    if let (Some(cause), Some(cause_ty)) = (args.get(2), arg_tys.get(2))
        && !cause_is_error(cx, cause_ty)
    {
        let primary = cx.body.expr(*cause).span;
        let secondary = raise_op_span(cx, callee);
        cx.diagnostics.push(e0702(
            cause_ty,
            &Ty::Existential(ExistentialKind::Error),
            primary,
            secondary,
            cx.interner,
        ));
    }

    Ty::Nothing
}

/// Whether `ty` may flow into a `Panic::raise` `cause` slot — the closed `Error`
/// existential. Another `Error` value satisfies it by identity; a concrete type
/// composing the `Error` trait packs into it; an `or`-union of such packs whole;
/// the `Unknown` fail-soft sentinel and the `Nothing` bottom pack vacuously.
/// Anything else is an E0702 ("cause must be an `Error`").
fn cause_is_error(cx: &Walker<'_>, ty: &Ty) -> bool {
    match ty {
        Ty::Existential(ExistentialKind::Error) | Ty::Unknown | Ty::Nothing => true,
        Ty::Nominal { id, .. } => type_composes_error(cx, *id),
        Ty::Union(members) => members.iter().all(|m| cause_is_error(cx, m)),
        _ => false,
    }
}

/// Whether the type (or its `data` parent, for a variant) declares `composes
/// Error`. Recognition is by trait-head name, mirroring the `AssertViolation`
/// name probe, pending a well-known-`TypeId` registry.
fn type_composes_error(cx: &Walker<'_>, id: TypeId) -> bool {
    let owner = cx.interner.variant_parent(id).unwrap_or(id);
    cx.interner
        .composed_traits(owner)
        .iter()
        .any(|sym| cx.interner.resolve(*sym) == ERROR_NAME)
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
