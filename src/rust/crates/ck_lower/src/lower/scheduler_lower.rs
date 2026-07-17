//! The `MA3c-2b` kernel-cycle desugaring — the pass-side half of
//! [`super::scheduler_facts`] (see its docs for why the one unbounded
//! back-edge is a sanctioned floor form and what stays CkLang).
//!
//! The emitted CFG is the `while<N>` shape MINUS the bound guard — the one
//! loop that deliberately has none:
//!
//! ```text
//! entry:   ctx = <ctx expr>            (bound once; the loop re-reads a local)
//!          Jump head
//! head:    r = Call(Scheduler::step, [ctx])
//!          <post-call raise check>      (a handler crash breaks OUT of the
//!                                        cycle: defers run, the frame returns,
//!                                        the pending cell rides to the caller)
//!          Branch (r != 0) ? head : exit
//! exit:    (lowering continues here)
//! ```
//!
//! ZERO new codegen: `Call` / `Branch` / the raise-cell check are exactly the
//! primitives every loop and every may-raise call already emit — the leaf is
//! the missing EDGE, not a new node. Indefiniteness note: the cycle's body is
//! the CkLang `step`, whose park (`Time::sleep` off `Clock::next_due`) is
//! where the kernel actually waits — the back-edge spins ONLY when `step`
//! reports runnable work (see the honesty laws in `Scheduler.ck`).

use ck_hir::{ExprId as HirExprId, FnId, ItemRef, Resolution};

use crate::floor_ir::{ExprKind, LetBinding, ScalarBinOp, StmtKind, Terminator};

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Desugar one armed `Scheduler::cycle(ctx)` call (the arity is the
    /// declared signature's, already type-checked; a mismatch here is
    /// defensive — [`LowerError::SchedulerShape`]). Splits the current block;
    /// on return the current block is the cycle's exit. Returns the dummy
    /// `Unit` value node.
    pub(super) fn lower_scheduler_cycle(
        &mut self,
        hid: HirExprId,
        step: FnId,
        args: &[HirExprId],
    ) -> Result<crate::floor_ir::ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let &[ctx] = args else {
            return Err(LowerError::SchedulerShape(span));
        };
        // Bind the ctx word once — the head re-reads the local per pass.
        let ctx_val = self.lower_expr(ctx)?;
        let ctx_local = self.fresh_local();
        self.local_words.insert(ctx_local, 1);
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::Simple(Some(ctx_local)),
                value: ctx_val,
            },
            span,
        );
        let head = self.builder.create_block(span);
        let exit = self.builder.create_block(span);
        let entry = self.current;
        self.builder.terminate(
            entry,
            Terminator::Jump {
                block: head,
                args: vec![],
            },
        );
        self.emit_cycle_head(step, (ctx_local, ctx), (head, exit), span)?;
        self.current = exit;
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// Fill the cycle's head: one `Call(step, [ctx])`, the sanctioned
    /// post-call raise check (a handler crash breaks OUT of the cycle: the
    /// propagation walk runs the enclosing defers and returns the frame),
    /// then `Branch (r != 0) ? head : exit` — the ONLY policy here is "go
    /// around while step says continue". Split from
    /// [`Self::lower_scheduler_cycle`] under the R4 function-LoC cap.
    fn emit_cycle_head(
        &mut self,
        step: FnId,
        ctx: (ck_hir::LocalId, HirExprId),
        blocks: (crate::floor_ir::BlockId, crate::floor_ir::BlockId),
        span: ck_span::Span,
    ) -> Result<(), LowerError> {
        let (ctx_local, ctx_hid) = ctx;
        let (head, exit) = blocks;
        self.current = head;
        let callee = self
            .builder
            .alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(step))), span);
        // `step(ctx: Region)` takes the ctx by value — carry the ctx's checked
        // type so the arg flattens to its two words (FC-a), never a lone base
        // pointer (`Region` became a genuine two-word record at the alloc slice).
        let ctx_ref = self.local_ref(ctx_local, span);
        self.record_type(ctx_ref, ctx_hid);
        let call = self.builder.alloc(
            ExprKind::Call {
                callee,
                args: vec![ctx_ref],
            },
            span,
        );
        let r = self.fresh_local();
        self.local_words.insert(r, 1);
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::Simple(Some(r)),
                value: call,
            },
            span,
        );
        self.emit_post_call_check(span)?;
        let r_read = self.local_ref(r, span);
        let zero = self.int_const(0, span);
        let cond = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Ne,
                ty: ck_hir::LeafRepr::word_int(),
                a: r_read,
                b: zero,
            },
            span,
        );
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(cond, bool_ty);
        self.builder.terminate(
            self.current,
            Terminator::Branch {
                cond,
                then_block: head,
                else_block: exit,
            },
        );
        Ok(())
    }
}
