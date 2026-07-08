//! The `FS7a` supervisor special-form desugaring — the pass-side half of
//! [`super::supervisor_facts`] (see its docs for the design and the
//! `Alloc` → `Call(Arena::alloc)` precedent it mirrors).
//!
//! Each form is a one-node composition of primitives that already exist —
//! LC7's [`ExprKind::CallIndirect`], FS5-Arena's arena-cell
//! [`ExprKind::CellBase`] + `Store`, and LC10's raise-cell
//! [`crate::floor_ir::ExprKind::CellBase`] `Load` — so
//! **codegen is untouched**: the emitted Floor IR is exactly what the LC7
//! gate, the arena-cell, and the raise-cell paths already emit mechanically.
//! The effect forms push their desugared statements here (the raise-lowering
//! precedent) and return a folded dummy as the call's `Unit` "value" (a no-op
//! in effect position); the value form (`raise_word`, `FS7b`) returns the
//! loaded cell word itself.

use ck_hir::{self as hir, ExprId as HirExprId};

use crate::arena_cell;
use crate::floor_ir::{ExprKind, IndirectSig, StmtKind};
use crate::raise_cell;

use super::supervisor_facts::SupervisorForm;
use super::{LowerError, Lowering, read_int};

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
            // `raise_word(offset)` — the `FS7b` value form: load one word of
            // the raise cell at a compile-time-constant offset (the pending
            // tag at 0, the raise site's words at 40/48/56). The offset must
            // be an in-layout `Int` literal — anything else is an honest
            // shape error, never a computed cell address.
            (SupervisorForm::RaiseWord, &[offset]) => {
                let off = self.const_cell_offset(offset)?;
                let word = self.cell_load(off, span);
                self.record_type(word, hid);
                return Ok(word);
            }
            _ => return Err(LowerError::SupervisorShape(span)),
        }
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// Read a `raise_word` call's offset argument: a compile-time `Int`
    /// literal, word-aligned, with its whole word inside the raise cell's
    /// layout ([`raise_cell::SIZE`]). Anything else — a computed offset, a
    /// misaligned one, an out-of-cell one — is [`LowerError::SupervisorShape`].
    fn const_cell_offset(&self, offset: HirExprId) -> Result<u32, LowerError> {
        let node = self.hir.expr(offset);
        let hir::ExprKind::Lit(hir::Lit::Int) = node.kind else {
            return Err(LowerError::SupervisorShape(node.span));
        };
        let value = read_int(self.src, node.span)?;
        let off = u32::try_from(value).map_err(|_| LowerError::SupervisorShape(node.span))?;
        if off % 8 != 0 || off + 8 > raise_cell::SIZE {
            return Err(LowerError::SupervisorShape(node.span));
        }
        Ok(off)
    }

    /// Push `Store(arena cell, 0, value)` as an effect statement — the one
    /// writable pointer word of [`crate::arena_cell`].
    fn arena_cell_store(&mut self, value: crate::floor_ir::ExprId, span: ck_span::Span) {
        let slot = self
            .builder
            .cell_base(arena_cell::SYMBOL, arena_cell::SIZE, span);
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
