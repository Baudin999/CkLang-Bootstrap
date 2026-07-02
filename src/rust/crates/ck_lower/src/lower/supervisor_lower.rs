//! The `FS7a` supervisor special-form desugaring — the pass-side half of
//! [`super::supervisor_facts`] (see its docs for the design and the
//! `Alloc` → `Call(Arena::alloc)` precedent it mirrors).
//!
//! Each form is a one-node composition of primitives that already exist —
//! LC7's [`ExprKind::CallIndirect`] and FS5-Arena's [`ExprKind::ArenaSlot`] +
//! `Store` — so **codegen is untouched**: the emitted Floor IR is exactly what
//! the LC7 gate and the arena-cell paths already emit mechanically. The
//! desugared statements are pushed here (the raise-lowering precedent) and a
//! folded dummy is returned as the call's `Unit` "value" (a no-op in effect
//! position).

use ck_hir::ExprId as HirExprId;

use crate::floor_ir::{ExprKind, IndirectSig, StmtKind};

use super::supervisor_facts::SupervisorForm;
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Desugar one armed `Supervisor` special-form call (the arity is the
    /// declared signature's, already type-checked; a mismatch here is
    /// defensive). Returns the dummy `Unit` value node.
    pub(super) fn lower_supervisor_form(
        &mut self,
        hid: HirExprId,
        form: SupervisorForm,
        args: &[HirExprId],
    ) -> Result<crate::floor_ir::ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        match (form, args) {
            // `dispatch(behavior)` — call the compiled behavior through its
            // one-word pointer under the declared no-arg `Unit` signature
            // (the hoisted spawn body's ABI; env-carrying closures are LC8's).
            (SupervisorForm::Dispatch, &[behavior]) => {
                let fn_ptr = self.lower_expr(behavior)?;
                let call = self.builder.alloc(
                    ExprKind::CallIndirect {
                        fn_ptr,
                        sig: IndirectSig {
                            params: vec![],
                            ret: None,
                        },
                        args: vec![],
                    },
                    span,
                );
                self.push_stmt(StmtKind::Expr(call), span);
                // A behavior may raise (unknowable statically — the pointer
                // carries no raise facts): the sanctioned post-call check,
                // exactly the `Arena::alloc` desugaring's shape.
                self.emit_post_call_check(span)?;
            }
            // `adopt(region)` — store the region base into the current-arena
            // cell; every later `Arena::alloc` retarget reads it.
            (SupervisorForm::Adopt, &[region]) => {
                let value = self.lower_expr(region)?;
                self.arena_cell_store(value, span);
            }
            // `evict()` — clear the cell (the actor's arena is about to be
            // released wholesale; nothing may allocate through it after).
            (SupervisorForm::Evict, &[]) => {
                let zero = self.int_const(0, span);
                self.arena_cell_store(zero, span);
            }
            _ => return Err(LowerError::SupervisorShape(span)),
        }
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// Push `Store(ArenaSlot, 0, value)` as an effect statement — the one
    /// writable pointer word of [`crate::arena_cell`].
    fn arena_cell_store(&mut self, value: crate::floor_ir::ExprId, span: ck_span::Span) {
        let slot = self.builder.alloc(ExprKind::ArenaSlot, span);
        let store = self.builder.alloc(
            ExprKind::Store {
                addr: slot,
                offset: 0,
                value,
            },
            span,
        );
        self.push_stmt(StmtKind::Expr(store), span);
    }
}
