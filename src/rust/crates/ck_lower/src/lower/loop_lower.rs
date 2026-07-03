//! The loop desugaring (MA1.2) — `while<N>` through LC2 Floor-core blocks
//! with a back-edge, the `byte_copy_loop` (LC4) shape generalized to a user
//! body. ZERO new codegen: the emitted CFG is ordinary
//! `Branch`/`Jump`/`IntOp` blocks the mechanical walker already handles.
//!
//! ```text
//! entry:        Jump head(0)
//! head(i):      cond = <condition exprs>        (re-evaluated per iteration;
//!               Branch cond ? guard : exit       may split blocks itself)
//! guard:        ok = i < N
//!               Branch ok ? body : exceeded
//! exceeded:     Call(Bounds::exceeded)           (REAL CkLang raise —
//!               <post-call raise check>           IterationBound::Exceeded)
//!               Trap                              (unreachable: it always raises)
//! body:         <body block's statements>        (its own LC10 scope: defers
//!               Jump head(i + 1)                  run per iteration)
//! exit:         (lowering continues here)
//! ```
//!
//! **The bound is ENFORCED, not advisory** (the bounded-everything family's
//! uniform rule — `rec<N>` → `StackOverflow`, arena → OOM): iteration `N + 1`
//! beginning while the condition still holds calls the live stdlib's
//! `Bounds::exceeded`, whose `Panic::raise(IterationBound::Exceeded, …)`
//! rides the LC10 machinery — trappable, and untrapped it crashes the actor
//! at the boundary (exit 101). An UNARMED [`super::LoopFacts`] (no live
//! `Bounds.ck` in the closure) errors honestly instead of lowering an
//! unenforced bound.
//!
//! **Arena sizing** (`plan.md` §4, the loop-sizing rule): while lowering the
//! condition + body, [`super::Lowering::loop_factor`] is multiplied by the
//! declared bound, so every arena-allocation site inside prices × the bound
//! in the footprint walk ([`crate::arena`]); the CONDITION runs once more
//! than the body in the worst case (`N` passes + the final exit/exceeded
//! evaluation), so its sites price × (N + 1). Nested loops multiply. Frame
//! slots (`FrameAlloc`) stay ×1 by construction — Cranelift stack slots
//! reuse per iteration.

use ck_hir::{ExprId as HirExprId, ItemRef, Resolution};
use ck_types::{Primitive, Ty};

use ck_span::Span;

use crate::floor_ir::{BlockId, ConstVal, ExprId, ExprKind, IntBinOp, StmtKind, Terminator};

use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Desugar a `while<N> condition { body }` (see the module docs). Splits
    /// the current block; on return the current block is the loop's exit.
    /// The returned id is a `Unit`-position dummy constant (a loop is a
    /// statement — its value is never read).
    pub(super) fn lower_while_loop(
        &mut self,
        hid: HirExprId,
        bound: Option<u64>,
        condition: HirExprId,
        body: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        // A parser-recovered missing/malformed bound (E0123/E0124 already
        // diagnosed) or an unarmed closure (no live `Bounds.ck`) cannot lower
        // an ENFORCED bound — the honest error, never an unbounded spin.
        let Some(bound) = bound else {
            return Err(LowerError::LoopUnsupported(span));
        };
        if self.loop_facts.exceeded_target().is_none() {
            return Err(LowerError::LoopUnsupported(span));
        }

        let head = self.builder.create_block(span);
        let guard = self.builder.create_block(span);
        let exceeded = self.builder.create_block(span);
        let body_block = self.builder.create_block(span);
        let exit = self.builder.create_block(span);
        let i = self.fresh_local();
        self.builder.add_param(head, i);
        self.local_words.insert(i, 1);

        // entry: Jump head(0) — materializes the counter param (the
        // first-jump param rule, the byte-copy-loop precedent).
        let zero = self.builder.alloc(ExprKind::Const(ConstVal::Int(0)), span);
        let entry = self.current;
        self.builder.terminate(
            entry,
            Terminator::Jump {
                block: head,
                args: vec![zero],
            },
        );

        // head: the condition, re-evaluated per iteration. Its own lowering
        // may split blocks (a match-condition), so the Branch lands on
        // whatever block the evaluation ends in. Sized × (bound + 1): the
        // condition runs once more than the body in the worst case.
        self.current = head;
        let outer_factor = self.loop_factor;
        self.loop_factor = outer_factor.saturating_mul(bound.saturating_add(1));
        let cond = self.lower_expr(condition)?;
        self.loop_factor = outer_factor;
        self.builder.terminate(
            self.current,
            Terminator::Branch {
                cond,
                then_block: guard,
                else_block: exit,
            },
        );

        self.emit_bound_guard((guard, body_block, exceeded), (i, bound), span)?;
        self.emit_loop_back_edge((body_block, head), (i, body), (bound, outer_factor), span)?;

        // exit: the loop is a statement — its value is a never-read dummy.
        self.current = exit;
        let dummy = self.builder.alloc(ExprKind::Const(ConstVal::Int(0)), span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// Fill the guard + exceeded blocks: `i < N ? body : exceeded`, and the
    /// exceeded path's injected `Call(Bounds::exceeded)` — the REAL CkLang
    /// raise — plus the sanctioned post-call check (the `arena_alloc_local`
    /// precedent). The fall-through after the check is unreachable (the
    /// callee always raises), so it Traps like an exhaustive match's
    /// impossible arm. `blocks` is `(guard, body_block, exceeded)`.
    fn emit_bound_guard(
        &mut self,
        blocks: (BlockId, BlockId, BlockId),
        counter: (ck_hir::LocalId, u64),
        span: Span,
    ) -> Result<(), LowerError> {
        let (guard, body_block, exceeded) = blocks;
        let (i, bound) = counter;
        self.current = guard;
        let i_read = self.local_ref(i, span);
        let n = self.builder.alloc(
            ExprKind::Const(ConstVal::Int(i64::try_from(bound).unwrap_or(i64::MAX))),
            span,
        );
        let ok = self.builder.alloc(
            ExprKind::IntOp {
                op: IntBinOp::Lt,
                a: i_read,
                b: n,
            },
            span,
        );
        self.builder.record_type(ok, Ty::Primitive(Primitive::Bool));
        self.builder.terminate(
            guard,
            Terminator::Branch {
                cond: ok,
                then_block: body_block,
                else_block: exceeded,
            },
        );
        self.current = exceeded;
        let exceeded_fn = self
            .loop_facts
            .exceeded_target()
            .ok_or(LowerError::LoopUnsupported(span))?;
        let callee = self.builder.alloc(
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(exceeded_fn))),
            span,
        );
        let call = self.builder.alloc(
            ExprKind::Call {
                callee,
                args: Vec::new(),
            },
            span,
        );
        self.push_stmt(StmtKind::Expr(call), span);
        self.emit_post_call_check(span)?;
        self.builder.terminate(self.current, Terminator::Trap);
        Ok(())
    }

    /// Fill the loop body block (its own LC10 scope — defers run per
    /// iteration) and the back-edge `Jump head(i + 1)`. The body's
    /// arena-allocation sites price × the declared bound (nested loops
    /// multiply through `factors = (bound, outer_factor)`).
    fn emit_loop_back_edge(
        &mut self,
        blocks: (BlockId, BlockId),
        vars: (ck_hir::LocalId, HirExprId),
        factors: (u64, u64),
        span: Span,
    ) -> Result<(), LowerError> {
        let (body_block, head) = blocks;
        let (i, body) = vars;
        let (bound, outer_factor) = factors;
        self.current = body_block;
        self.loop_factor = outer_factor.saturating_mul(bound);
        let _ = self.lower_expr(body)?;
        self.loop_factor = outer_factor;
        let i_again = self.local_ref(i, span);
        let one = self.builder.alloc(ExprKind::Const(ConstVal::Int(1)), span);
        let next = self.builder.alloc(
            ExprKind::IntOp {
                op: IntBinOp::Add,
                a: i_again,
                b: one,
            },
            span,
        );
        self.builder.terminate(
            self.current,
            Terminator::Jump {
                block: head,
                args: vec![next],
            },
        );
        Ok(())
    }
}
