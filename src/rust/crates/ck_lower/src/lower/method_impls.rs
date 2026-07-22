//! The driver-settled **impl-method dispatch** table the pass consumes (T-1b) —
//! the trait-method-call channel beside [`super::stamps`]'s generic-call one.
//!
//! A resolved `r.f(args…)` method call is static, compile-time dispatch
//! (`plan_coherence.md` §1a — no vtable): the operand types select exactly one
//! `impl`, whose method has a minted [`FnId`]. The DRIVER settles that choice —
//! it holds the coherence table (`impl_of`) and the interner registry
//! (`(ImplId, method) → FnId`), which `ck_lower` must not depend on — and hands
//! this table down, keyed by the call's **method-name span** (globally unique
//! in the closure, the same key discipline as [`super::GenericStamps`]). The
//! pass then rewrites each resolved `MethodCall` to a direct
//! `Call(Ref(Item(Fn)))` with data-last arguments (`args…, receiver`).
//!
//! An empty table is the honest default: an unresolved method call (or one on a
//! path the driver did not settle) keeps the pre-T-1b behaviour — a list-mutation
//! method desugars, anything else is a spanned `Unsupported` codegen rejects.

use std::collections::HashMap;

use ck_hir::{self as hir, ExprId as HirExprId, FnId, Symbol};
use ck_span::Span;

use crate::floor_ir::{ExprKind, ListMethod};

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Lower method-call sugar. T-1b — the linchpin: a resolved trait method
    /// call the driver settled to a concrete impl method lowers to an ordinary
    /// **direct** `Call` (compile-time static dispatch, `plan_coherence.md`
    /// §1a — no vtable, no name-keyed dispatch), data-last: `Tr::m(args…,
    /// receiver)`. The receiver is lowered first (source-evaluation order) but
    /// occupies the final argument slot. This is where the old
    /// `MethodCall → Unsupported` dead-end for a resolved trait method is now
    /// dead; discovery (`user_callees`) auto-finds the emitted `Ref`.
    ///
    /// A call the driver did not settle keeps the pre-T-1b behaviour: a mock
    /// list-mutation method (`append` / `clear`, E4) desugars to a
    /// [`ExprKind::ListMutate`]; a `send` is the `MA2c` honest error (message
    /// delivery is MA3's slice — an explicit spanned
    /// [`LowerError::SendUnsupported`], recognized by its source spelling so no
    /// driver threads an interned symbol for a method that never lowers); any
    /// other unrecognized method stays a spanned `Unsupported`.
    pub(super) fn lower_method_call(
        &mut self,
        receiver: HirExprId,
        method: Symbol,
        method_span: Span,
        args: &[HirExprId],
    ) -> Result<ExprKind, LowerError> {
        if let Some(fn_id) = self.method_impls.lookup(method_span) {
            let recv = self.lower_expr(receiver)?;
            let mut lowered = self.lower_all(args)?;
            lowered.push(recv);
            // The direct-to-instruction inline law (`plan_traits.md` §4,
            // `plan_coherence.md` §1a): when the driver settled that this impl
            // method's body is a single floor leaf forwarding its parameters, the
            // resolved call emits **that leaf inline** over the same operands —
            // codegen's intrinsic-target fold then collapses it to one machine op
            // (`iadd`/`slt`/…), never a `Call` to the one-instruction impl fn. Any
            // other impl keeps its ordinary monomorphized `Call`. The operand
            // order is preserved, so this is a pure emission choice — no dispatch,
            // coherence, or codegen change (the shape decision is the driver's, the
            // emission this pass's).
            let target = self.method_impls.inline_leaf(method_span).unwrap_or(fn_id);
            let callee = self.builder.alloc(
                ExprKind::Ref(hir::Resolution::Item(hir::ItemRef::Fn(target))),
                method_span,
            );
            return Ok(ExprKind::Call {
                callee,
                args: lowered,
            });
        }
        // `mailbox.send(msg)` on a typed `Mailbox<Actor>` (dummy_supervisor
        // model): the driver settled the actor's `receive` handler off the
        // receiver's tag. Lower to a direct synchronous dispatch — `receive(msg)`
        // — the no-scheduler delivery (send *is* the dispatch). The message alone
        // crosses: `receive` takes it, and the mailbox value is a compile-time
        // tag, never a runtime argument, so the receiver is not lowered (the ring
        // is sized by `install::<Actor>()`; its buffered drain is the scheduler
        // slice). This precedes the `MA2c` honest error below, which still fires
        // for a `.send` the driver did not settle (an actor-reference send).
        if let Some(receive_fn) = self.method_impls.send_target(method_span) {
            let msg = self.lower_all(args)?;
            let callee = self.builder.alloc(
                ExprKind::Ref(hir::Resolution::Item(hir::ItemRef::Fn(receive_fn))),
                method_span,
            );
            return Ok(ExprKind::Call { callee, args: msg });
        }
        if self.span_text(method_span) == "send" {
            return Err(LowerError::SendUnsupported(method_span));
        }
        match self.classify_method(method) {
            Some(list_method) => Ok(ExprKind::ListMutate {
                receiver: self.lower_expr(receiver)?,
                method: list_method,
                args: self.lower_all(args)?,
            }),
            None => Ok(ExprKind::Unsupported),
        }
    }

    /// The source text under `span` — the method-name reader for
    /// [`Self::lower_method_call`]. Out-of-range spans (a synthesized node)
    /// read as empty.
    fn span_text(&self, span: Span) -> &str {
        self.src
            .get(span.start.to_usize()..span.end.to_usize())
            .unwrap_or("")
    }

    /// Classify a method-call name into a [`ListMethod`], or `None` if it is
    /// neither `append` nor `clear`.
    fn classify_method(&self, method: Symbol) -> Option<ListMethod> {
        if Some(method) == self.methods.append {
            Some(ListMethod::Append)
        } else if Some(method) == self.methods.clear {
            Some(ListMethod::Clear)
        } else {
            None
        }
    }
}

/// The driver-settled dispatch table for one body: each resolved method call's
/// **method-name span** mapped to the impl method [`FnId`] it must target.
#[derive(Debug, Default, Clone)]
pub struct MethodImpls {
    by_method_span: HashMap<Span, FnId>,
    /// The direct-to-instruction inline map (`plan_traits.md` §4): a resolved
    /// method call whose impl body is a single floor leaf forwarding its
    /// parameters maps here to that leaf's [`FnId`], so the pass emits the leaf
    /// inline instead of a `Call` to the one-instruction impl fn. A shape the
    /// driver settled off the impl body ([`ck_types::ConstEvalBodies::inline_leaf`]);
    /// a via-trait impl contributes no entry and keeps its ordinary `Call`.
    inline_by_method_span: HashMap<Span, FnId>,
    /// The typed-mailbox send channel (`mailbox.send(msg)`): a resolved send's
    /// method-name span → the actor `receive` handler [`FnId`] the driver settled
    /// off the receiver's `Mailbox<Actor>` tag. A hit lowers the send to a direct
    /// synchronous dispatch `receive(msg)` — the message alone crosses (not
    /// data-last; the mailbox value is a compile-time tag, not a runtime arg).
    send_by_method_span: HashMap<Span, FnId>,
}

impl MethodImpls {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Drop every direct-to-instruction inline entry, keeping only the ordinary
    /// dispatch (span → impl `FnId`). A body whose operator operands can only be
    /// materialized through the call-argument path — the transitional E3 mock op
    /// body, whose `state { }` fields lower to outer-frame `Ref(Local)`s the mock
    /// region read resolves but the inline leaf's scalar-operand path does not —
    /// keeps its ordinary impl `Call`s (there is no hot loop there to inline).
    pub fn clear_inline(&mut self) {
        self.inline_by_method_span.clear();
    }

    /// Record that the method call whose method-name token occupies `span`
    /// dispatches to the impl method `fn_id`.
    pub fn insert(&mut self, span: Span, fn_id: FnId) {
        self.by_method_span.insert(span, fn_id);
    }

    /// Record that the resolved method call at `span` inlines to the floor leaf
    /// `leaf` — its impl body is that one leaf, forwarding the parameters
    /// (`ck_types::ConstEvalBodies::inline_leaf`). Set only alongside an
    /// [`Self::insert`] for the same span.
    pub fn insert_inline(&mut self, span: Span, leaf: FnId) {
        self.inline_by_method_span.insert(span, leaf);
    }

    /// The impl method the call whose method-name token occupies `span`
    /// dispatches to, if the driver settled one.
    #[must_use]
    pub fn lookup(&self, span: Span) -> Option<FnId> {
        self.by_method_span.get(&span).copied()
    }

    /// Record that the typed-mailbox send whose method-name token occupies
    /// `span` dispatches to the actor `receive` handler `receive_fn`.
    pub fn insert_send(&mut self, span: Span, receive_fn: FnId) {
        self.send_by_method_span.insert(span, receive_fn);
    }

    /// The actor `receive` handler a typed-mailbox send at `span` dispatches to,
    /// if the driver settled one off the receiver's `Mailbox<Actor>` tag.
    #[must_use]
    pub fn send_target(&self, span: Span) -> Option<FnId> {
        self.send_by_method_span.get(&span).copied()
    }

    /// The floor leaf the call whose method-name token occupies `span` inlines
    /// to (its impl body is one leaf forwarding the parameters), if the driver
    /// settled the direct-to-instruction shape for it.
    #[must_use]
    pub fn inline_leaf(&self, span: Span) -> Option<FnId> {
        self.inline_by_method_span.get(&span).copied()
    }

    /// Whether the table holds no dispatches.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_method_span.is_empty()
    }
}
