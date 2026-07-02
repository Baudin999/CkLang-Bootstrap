//! The FS-test special-form desugaring — the pass-side half of
//! [`super::test_facts`] (see its docs for the design and the `FS7a` precedent
//! it mirrors).
//!
//! Each form is a one-node composition of primitives that already exist —
//! LC4's byte-copy loop ([`super::str_lower`]'s `byte_copy_loop`, reused, not
//! re-derived), the `StrPair` split, and FS5-Arena-style cell `Load`/`Store`s
//! over the new [`ExprKind::TestSlot`] — so **codegen gains exactly one
//! mechanical arm** (the test cell's address). The effect forms push their
//! desugared statements and return a folded dummy as the call's `Unit` value;
//! the value forms (`str_len` / `head` / `entries`) return the loaded word.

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
            // `append_str(region, offset, s)` — copy `s`'s bytes to
            // `region + offset`: split the String into `(ptr, len)` locals,
            // bind the destination address, and lay the LC4 byte-copy loop.
            (TestForm::AppendStr, &[region, offset, s]) => {
                let base = self.lower_expr(region)?;
                let base_local = self.bind_scalar(base, span);
                let off = self.lower_expr(offset)?;
                let value = self.lower_expr(s)?;
                let (ptr, len) = self.bind_str_pair(value, span);
                let base_ref = self.local_ref(base_local, span);
                let dst = self.builder.alloc(
                    ExprKind::Offset {
                        base: base_ref,
                        index: off,
                        stride: 1,
                    },
                    span,
                );
                let dst_local = self.bind_scalar(dst, span);
                self.byte_copy_loop(dst_local, ptr, len, span);
            }
            // `str_len(s)` — the String value's length word (the value form).
            (TestForm::StrLen, &[s]) => {
                let value = self.lower_expr(s)?;
                let (_ptr, len) = self.bind_str_pair(value, span);
                let word = self.local_ref(len, span);
                self.record_type(word, hid);
                return Ok(word);
            }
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
            // `disarm()` — clear both cell words (the regions are about to be
            // released; nothing may read them after).
            (TestForm::Disarm, &[]) => {
                let zero_head = self.int_const(0, span);
                self.test_cell_store(test_cell::HEAD, zero_head, span);
                let zero_entries = self.int_const(0, span);
                self.test_cell_store(test_cell::ENTRIES, zero_entries, span);
            }
            _ => return Err(LowerError::SupervisorShape(span)),
        }
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }

    /// Push `Store(TestSlot, offset, value)` as an effect statement — one of
    /// the two writable words of [`crate::test_cell`].
    fn test_cell_store(&mut self, offset: u32, value: crate::floor_ir::ExprId, span: Span) {
        let slot = self.builder.alloc(ExprKind::TestSlot, span);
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

    /// `Load(TestSlot, offset)` — one cell word, typed with the call node's
    /// checked type (the special form is declared `-> Region`).
    fn test_cell_load(
        &mut self,
        hid: HirExprId,
        offset: u32,
        span: Span,
    ) -> crate::floor_ir::ExprId {
        let slot = self.builder.alloc(ExprKind::TestSlot, span);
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
