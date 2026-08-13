//! The FS-test special-form desugaring — the pass-side half of
//! [`super::test_facts`] (see its docs for the design and the `Alloc` →
//! `Call(Arena::alloc)` precedent it mirrors).
//!
//! Each form is a cell `Load`/`Store` over the test cell's
//! [`ExprKind::CellBase`] (the [`crate::arena_cell`] shape) — codegen's one
//! mechanical arm is the test cell's address. The effect forms push their
//! desugared statements and return a folded dummy as the call's `Unit` value;
//! the value forms (`head` / `entries`) return the loaded word.

use ck_hir::ExprId as HirExprId;
use ck_span::Span;

use crate::floor_ir::{ExprKind, StmtKind};
use crate::layout::ValueRepr;
use crate::test_cell;

use super::test_facts::TestForm;
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Desugar one armed test-floor special-form call (the arity is the
    /// declared signature's, already type-checked; a mismatch here is
    /// defensive). Returns the dummy `Unit` value node for the effect forms,
    /// the loaded word for the value forms.
    pub(super) fn lower_test_form(
        &mut self,
        hid: HirExprId,
        form: TestForm,
        args: &[HirExprId],
    ) -> Result<crate::floor_ir::ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        match (form, args) {
            // `arm(head, entries)` — store both region bases into the cell.
            (TestForm::Arm, &[head, entries]) => {
                let head_value = self.lower_expr(head)?;
                self.test_cell_store(test_cell::HEAD, head_value, span);
                let entries_value = self.lower_expr(entries)?;
                self.test_cell_store(test_cell::ENTRIES, entries_value, span);
            }
            // `head()` / `entries()` — load one cell word (the value forms).
            (TestForm::Head, &[]) => return Ok(self.test_cell_load(hid, test_cell::HEAD, span)),
            (TestForm::Entries, &[]) => {
                return Ok(self.test_cell_load(hid, test_cell::ENTRIES, span));
            }
            // `disarm()` — clear both fields' BASE words (the regions are about
            // to be released; nothing may read them after). A zero base is what
            // makes a field unusable, and the base word is the only one any
            // reader loads, so the trailing size words are left as they lie
            // rather than storing a `Region`-shaped zero the surface cannot
            // spell.
            (TestForm::Disarm, &[]) => {
                let zero_head = self.int_const(0, span);
                self.test_cell_store(test_cell::HEAD, zero_head, span);
                let zero_entries = self.int_const(0, span);
                self.test_cell_store(test_cell::ENTRIES, zero_entries, span);
            }
            _ => return Err(LowerError::TestFormShape(span)),
        }
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// Push `Store(test cell, offset, value)` as an effect statement — into one
    /// of the two `Region` fields of [`crate::test_cell`]. A `Region` value
    /// stores WHOLE (both its words), which is why the field offsets are a
    /// `Region` apart and the cell's size is Σ over them: a store takes all of
    /// a value or refuses it (owner ruling #25).
    fn test_cell_store(&mut self, offset: u32, value: crate::floor_ir::ExprId, span: Span) {
        let slot = self
            .builder
            .cell_base(test_cell::SYMBOL, test_cell::SIZE, span);
        let store = self.builder.alloc(
            ExprKind::Store {
                addr: slot,
                offset,
                value,
            },
            span,
        );
        self.push_stmt(StmtKind::Expr(store), span);
    }

    /// `Load(test cell, offset)` — one cell word, typed with the call node's
    /// checked type (the special form is declared `-> Region`).
    fn test_cell_load(
        &mut self,
        hid: HirExprId,
        offset: u32,
        span: Span,
    ) -> crate::floor_ir::ExprId {
        let slot = self
            .builder
            .cell_base(test_cell::SYMBOL, test_cell::SIZE, span);
        let word = self.builder.alloc(
            ExprKind::Load {
                addr: slot,
                offset,
                repr: ValueRepr::Int,
            },
            span,
        );
        self.record_type(word, hid);
        word
    }
}
