//! Typing `target.send(msg)` — `MA2c`'s `.send` arm of the method-call walk.
//!
//! `send` is not a trait method: it is the actor model's one built-in call
//! site (`docs/actors.md` · "Inter-actor transport": "the source-level call
//! site is always `target.send(msg)`"). The body walker's method-call entry
//! ([`crate::method_call::synth_method_call`]) diverts here when the
//! receiver's synthesized type is a [`Ty::Actor`] and the method is named
//! `send`, **before** the trait tables are consulted — a `.send` on an actor
//! reference never resolves as trait sugar.
//!
//! The check itself is one `assignable` sweep over the target's
//! [receive set](crate::ReceiveSetTable): the message's synthesized type must
//! be assignable to **some** declared `receive<T>` entry (a `data` variant
//! flows into its parent union through the ordinary case-2 membership). A
//! miss is **E0736**. A send through the opaque `sender` (`Actor<_>`) is
//! fire-and-forget and unchecked by design — which actor it names is a
//! runtime fact ("for typed reply, embed the reply channel in the message").
//!
//! `send` returns [`Ty::Unit`]: delivery has no source-visible result (the
//! mailbox/scheduler transport is MA3's slice — no send lowers yet).

use ck_hir::{ActorId, ExprId};
use ck_span::Span;

use crate::check::Walker;
use crate::diag::{e0701, e0736};
use crate::{ActorTarget, Ty, assignable};

/// The interned spelling the method-call walk recognizes as the actor send.
pub(crate) const SEND_METHOD: &str = "send";

/// The interned name of the typed-mailbox transport type `Mailbox<Actor>`.
/// Recognition is by name for the same reason as
/// [`crate::check_util::ASSERT_VIOLATION`]: v0 has no well-known-`TypeId`
/// registry yet, and the global type-uniqueness rule reserves the name.
pub(crate) const MAILBOX_NAME: &str = "Mailbox";

/// The ambient reply binder's spelling — the resolver binds it synthetically
/// into every `receive` body, and [`crate::check`] seeds it as `Actor<_>`.
pub(crate) const SENDER_BINDER: &str = "sender";

/// Type one `target.send(msg)` call. Synthesizes every argument (side-table
/// totality), enforces the one-message arity, and — for a
/// [`Declared`](ActorTarget::Declared) target — checks the message type
/// against the target's receive set (**E0736** on a miss). Always types the
/// call as [`Ty::Unit`].
pub(crate) fn synth_actor_send(
    cx: &mut Walker<'_>,
    target: ActorTarget,
    method_span: Span,
    args: &[ExprId],
) -> Ty {
    let arg_tys: Vec<Ty> = args.iter().map(|a| cx.synth(*a)).collect();
    if args.len() != 1 {
        // `send` takes exactly the message. The method-name span doubles as
        // the "declared here" anchor: `send` is built-in, so there is no user
        // declaration site to point at.
        cx.diagnostics
            .push(e0701(1, args.len(), method_span, method_span));
        return Ty::Unit;
    }
    let msg_ty = &arg_tys[0];
    if let ActorTarget::Declared(actor) = target {
        check_message_in_receive_set(cx, actor, msg_ty, cx.body.expr(args[0]).span);
    }
    Ty::Unit
}

/// Type one `mailbox.send(msg)` call on a typed `Mailbox<Actor>`. The delivery
/// target is the actor tagged in the receiver's type arg (`Mailbox<Bar>` →
/// `Bar`); everything else mirrors [`synth_actor_send`]: one-message arity, the
/// receive-set membership check (**E0736**), and a `Ty::Unit` result. A mailbox
/// whose tag is not a declared actor (`Unknown`/opaque) skips the check
/// fail-soft — its real error already fired at the type-arg site.
pub(crate) fn synth_mailbox_send(
    cx: &mut Walker<'_>,
    type_args: &[Ty],
    method_span: Span,
    args: &[ExprId],
) -> Ty {
    let arg_tys: Vec<Ty> = args.iter().map(|a| cx.synth(*a)).collect();
    if args.len() != 1 {
        cx.diagnostics
            .push(e0701(1, args.len(), method_span, method_span));
        return Ty::Unit;
    }
    if let Some(Ty::Actor(ActorTarget::Declared(actor))) = type_args.first() {
        check_message_in_receive_set(cx, *actor, &arg_tys[0], cx.body.expr(args[0]).span);
    }
    Ty::Unit
}

/// The receive-set membership check: `msg_ty` must be assignable to some
/// entry of `actor`'s declared receive set. Skips (fail-soft, no cascade)
/// when the message type is [`Ty::Unknown`] (its real error already fired) or
/// when any set entry is `Unknown` (an entry the lift could not pin — absence
/// cannot be proven against it). [`Ty::Nothing`] flows into any entry through
/// `assignable`'s case 3, but an actor with an empty set still rejects it —
/// guarded explicitly so a diverging message expression never cascades.
fn check_message_in_receive_set(cx: &mut Walker<'_>, actor: ActorId, msg_ty: &Ty, msg_span: Span) {
    if matches!(msg_ty, Ty::Unknown | Ty::Nothing) {
        return;
    }
    let entries = cx.receive_sets.entries(actor);
    if entries.iter().any(|e| matches!(e.ty, Ty::Unknown)) {
        return;
    }
    if entries.iter().any(|e| assignable(msg_ty, &e.ty)) {
        return;
    }
    let data = *cx.interner.actor_data(actor);
    let name = cx.interner.resolve(data.name).to_owned();
    cx.diagnostics
        .push(e0736(&name, msg_ty, msg_span, data.span, cx.interner));
}
