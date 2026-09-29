//! Bare-angle **qualified trait-call** lowering `Trait<Args>::method(a, b)`
//! (`plan_values_02.md` §1b, debt #33) — split out of [`super`] (`lower/mod.rs`)
//! so each file stays under the R3 per-file line cap, mirroring `match_lower`.
//! An `impl super::Lowering` block over the same per-body lowering state.
//!
//! This surface routes into the SAME method-call dispatch as `r.f(…)` sugar (a
//! data-last [`ExprKind::MethodCall`]), never a second path: the type stage's TY5
//! resolution settles the concrete impl from the coherence table, the driver
//! crosses `(ImplId, method) → FnId`, and the pass rewrites it to a direct
//! `Call(Ref(Item(Fn)))`. The trait's explicit type args need no HIR slot — the
//! coherence table keys on the operand types (the args, coercion-pinned to match).

use ck_hir::{ExprId, ExprKind};
use ck_span::Span;
use ck_syntax::{CallExpr, SyntaxKind, SyntaxNode, child_nodes};

impl super::Lowering<'_> {
    /// Lower the bare-angle qualified trait call `Trait<Args>::method(a, b)` to a
    /// data-last [`ExprKind::MethodCall`], or `None` when the callee is not this
    /// surface (fall through to the ordinary value-callee `Call`). The surface is
    /// identified purely syntactically by the one shared recogniser
    /// [`crate::trait_call::qualified_trait_call_callee`] — a callee `PathExpr`
    /// with a **direct** `GenericArgs` child and a trailing method segment — so no
    /// name resolution is needed here. **Data-last**: the trailing argument becomes
    /// the receiver (the method's final parameter), the leading arguments its
    /// leading parameters — the exact operand order `resolve_method_call` projects
    /// the coherence key from.
    pub(super) fn try_lower_qualified_trait_call(
        &mut self,
        node: &SyntaxNode,
        call: Option<CallExpr<'_>>,
        span: Span,
    ) -> Option<ExprId> {
        let path = crate::trait_call::qualified_trait_call_callee(node)
            .or_else(|| crate::trait_call::bare_trait_call_callee(node, self.src, self.interner))?;
        let call = call?;
        // A turbofish-PINNED trait call (`Spawn::spawn::<Main::Main>(sup)`,
        // `Actor::start::<Main::Main>()`) dispatches by its PIN, not by an
        // operand (the pin names the implementing type, which a zero-operand
        // call has no operand to supply), so it must NOT ride the operand-keyed
        // `MethodCall` path. Fall through to the plain-call lowering: the
        // resolver skips the trait-headed callee and the checker settles the
        // pin against the one coherence law (`ck_types::pinned_call`) — the
        // niladic form already travelled this road via the zero-arg fall
        // through below; this makes the arg-carrying form take the same one.
        if CallExpr::from_node(node)
            .and_then(|c| c.callee())
            .is_some_and(|callee| child_nodes(callee).any(|n| n.kind == SyntaxKind::Turbofish))
        {
            return None;
        }
        // The method is the LAST segment; the trait head precedes it
        // (`Trait<…>::method`) — the recogniser guarantees ≥ 2 segments.
        let method_tok = path.segments().last()?;
        let method = self.interner.intern(method_tok.text(self.src));
        // Data-last: split the trailing argument off as the receiver. A zero-arg
        // qualified call has no operand to dispatch on — fall through.
        let arg_nodes: Vec<_> = call.args().collect();
        let (receiver_node, leading) = arg_nodes.split_last()?;
        let receiver = self.lower_expr(receiver_node);
        let args: Vec<ExprId> = leading.iter().map(|a| self.lower_expr(a)).collect();
        Some(self.builder.alloc(
            ExprKind::MethodCall {
                receiver,
                method,
                method_span: method_tok.span,
                args,
            },
            span,
        ))
    }
}
