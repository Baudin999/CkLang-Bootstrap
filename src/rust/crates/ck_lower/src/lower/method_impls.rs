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
            let callee = self.builder.alloc(
                ExprKind::Ref(hir::Resolution::Item(hir::ItemRef::Fn(fn_id))),
                method_span,
            );
            return Ok(ExprKind::Call {
                callee,
                args: lowered,
            });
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
}

impl MethodImpls {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record that the method call whose method-name token occupies `span`
    /// dispatches to the impl method `fn_id`.
    pub fn insert(&mut self, span: Span, fn_id: FnId) {
        self.by_method_span.insert(span, fn_id);
    }

    /// The impl method the call whose method-name token occupies `span`
    /// dispatches to, if the driver settled one.
    #[must_use]
    pub fn lookup(&self, span: Span) -> Option<FnId> {
        self.by_method_span.get(&span).copied()
    }

    /// Whether the table holds no dispatches.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_method_span.is_empty()
    }
}
