//! A `defer` body's emission (LC10, V5): the body is checked like any other
//! code, and a raise inside it ends the body at its exit. Split from
//! [`super::raise_prop`] (the raise site and the propagation walk) to stay
//! under the R3 per-file line-count cap. See `raise_lower` for the design
//! notes.

use ck_hir::{self as hir, ExprId as HirExprId};
use ck_span::Span;

use crate::floor_ir::{BlockId, ExprKind, ScalarBinOp, Terminator};
use crate::layout::ValueRepr;
use crate::raise_cell;

use super::raise_facts::{RaiseScope, ScopeEvent};
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Emit one registered defer's expression for effect, checked like any
    /// other code: a raise inside the body ends the body at its exit, so
    /// nothing after it runs and no zero slot of a raising call is read as a
    /// value.
    ///
    /// `propagating`: the walk runs this defer with a raise pending, and the
    /// raise cell holds it: tag, name, hint, site, payload and trail. A body
    /// that can touch the cell (it emitted a check or a raise) runs against a
    /// cleared cell, and the whole carried cell is set aside in a frame first,
    /// because a raise the body traps, even inside a callee, rewrites every
    /// word of it. At the exit a raise the body let escape stands ("last raise
    /// wins"); otherwise the set-aside cell is copied back, word for word, and
    /// the walk goes on carrying the raise it came in with. A body that cannot
    /// touch the cell costs nothing.
    ///
    /// The body is lowered in **statement position** — `defer { … }` is run
    /// for its effects and its value, if any, is discarded — so a tail-less
    /// block body (`defer { store(…); }`, the common shape) is the valueless
    /// form [`Self::lower_optional_value`] already reports as `None`, not an
    /// honest [`ExprKind::Unsupported`](crate::floor_ir::ExprKind::Unsupported).
    pub(super) fn emit_defer_expr(
        &mut self,
        e: HirExprId,
        span: Span,
        propagating: bool,
    ) -> Result<(), LowerError> {
        // The set-aside is filled after the body is lowered, when it is known
        // whether the body can touch the cell; its block runs first.
        let set_aside = self.builder.create_block(span);
        let body = self.builder.create_block(span);
        self.jump_to(set_aside);
        self.current = body;
        let before = self.propagations;
        let exit = self.builder.create_block(span);
        self.defer_exits.push((exit, self.scopes.len()));
        let value = self.lower_optional_value(e);
        self.defer_exits.pop();
        if let Some(id) = value? {
            self.push_effect(id, span);
        }
        self.jump_to(exit);
        let touches_cell = self.propagations != before;
        self.current = set_aside;
        let saved = (propagating && touches_cell).then(|| self.set_cell_aside(span));
        self.jump_to(body);
        self.current = exit;
        if let Some(saved) = saved {
            self.restore_unless_raised(saved, span);
        }
        Ok(())
    }

    /// End the current block with a jump to `block`.
    fn jump_to(&mut self, block: BlockId) {
        let cur = self.current;
        self.builder.terminate(
            cur,
            Terminator::Jump {
                block,
                args: vec![],
            },
        );
    }

    /// Copy every word of the raise cell into a fresh frame and clear the
    /// tag. Returns the frame's base local.
    fn set_cell_aside(&mut self, span: Span) -> hir::LocalId {
        let size = raise_cell::size_for(self.trail_capacity);
        let int_ty = self.builder.int_ty();
        let frame = self.bind_frame(size, &int_ty, span);
        for offset in (0..size).step_by(8) {
            let word = self.cell_load(offset, span);
            self.push_store(frame, offset, word, span);
        }
        let zero = self.int_const(0, span);
        self.cell_store(raise_cell::TAG, zero, span);
        frame
    }

    /// At a propagating defer's exit: when the body raised nothing, the cell
    /// takes back every word the frame `saved` set aside.
    fn restore_unless_raised(&mut self, saved: hir::LocalId, span: Span) {
        let tag = self.cell_load(raise_cell::TAG, span);
        let zero = self.int_const(0, span);
        let clear = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Eq,
                ty: ck_hir::LeafRepr::word_int(),
                a: tag,
                b: zero,
            },
            span,
        );
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(clear, bool_ty);
        let restore = self.builder.create_block(span);
        let after = self.builder.create_block(span);
        let cur = self.current;
        self.builder.terminate(
            cur,
            Terminator::Branch {
                cond: clear,
                then_block: restore,
                else_block: after,
            },
        );
        self.current = restore;
        let size = raise_cell::size_for(self.trail_capacity);
        for offset in (0..size).step_by(8) {
            let addr = self.local_ref(saved, span);
            let word = self.builder.alloc(
                ExprKind::Load {
                    addr,
                    offset,
                    repr: ValueRepr::Int,
                },
                span,
            );
            let int_ty = self.builder.int_ty();
            self.builder.record_type(word, int_ty);
            self.cell_store(offset, word, span);
        }
        self.jump_to(after);
        self.current = after;
    }

    /// Run the defer `d` of `scope` on a normal exit (a block's end, or a
    /// trap handler's), then check the cell: a raise the defer let escape
    /// walks the events `scope` registered before `d` and every enclosing
    /// scope, as a raise at that point would.
    pub(super) fn emit_exit_defer(
        &mut self,
        scope: &RaiseScope,
        d: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        self.emit_defer_expr(d, span, false)?;
        let before = scope
            .events
            .iter()
            .position(|ev| matches!(ev, ScopeEvent::Defer(e, _) if *e == d))
            .unwrap_or(0);
        self.scopes.push(RaiseScope {
            events: scope.events[..before].to_vec(),
        });
        let checked = self.emit_post_call_check(span);
        self.scopes.pop();
        checked
    }
}
