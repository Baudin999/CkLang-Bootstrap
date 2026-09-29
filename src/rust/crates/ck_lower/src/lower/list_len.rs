//! The list tier's **length** — the guard every index passes and the word an
//! append grows. Split from `list_slot`, which is WHERE an element is; this
//! file is WHETHER the slot holds a value.
//!
//! **Capacity is not length** (owner ruling, 2026-09-29). A read `xs[i]` is
//! lawful only for `i < len`, a write `xs[i] with mut v` only for `i <= len`
//! and `i < capacity`, and a write at `len` appends. [`Lowering::guarded_index`]
//! is the one guard both take, and [`Lowering::grow_on_append`] is the
//! append's length step.
//!
//! **The length lives in memory** (ruling R2): word 1 of the descriptor, at
//! the list's place, like a mutable record's field. An append stores the
//! grown length there, so a local, a record field, actor state and a list
//! element are one store, and nothing about a list's length threads through a
//! loop head or a match merge.
//!
//! Every length word is the floor's `usize` (ruling R4, `redesign_lists.md`):
//! its repr is the one every length op runs at, unsigned so a negative index
//! compares past the length and the capacity, and its type is the one each
//! length word records. Both are read off the settled leaf snapshot, never
//! spelled here.

use ck_hir::{ExprId as HirExprId, ItemRef, LeafRepr, LocalId, Resolution, TypeId};
use ck_span::Span;

use crate::floor_ir::{BlockId, ConstVal, ExprId, ExprKind, ScalarBinOp, StmtKind, Terminator};

use super::place::Place;
use super::{LowerError, Lowering};

/// Which bounds a guard enforces. A read needs a written slot (`i < len`).
/// A write needs no hole below it (`i <= len`) and a slot the reservation
/// holds (`i < capacity`): on a full list `len == capacity`, and a write at
/// `len` would land one slot past the buffer and grow `len` past what was
/// reserved. A read needs no capacity test, because every write kept
/// `len <= capacity` (cell `list_append_past_the_capacity_in_a_loop_raises`).
#[derive(Clone, Copy)]
pub(super) enum IndexGuard {
    Read,
    Write { capacity: u32 },
}

impl Lowering<'_> {
    /// Lower an index `i` once and bind it, so every test of the guard and
    /// the element's address read the one evaluation.
    pub(super) fn bind_index(
        &mut self,
        index: HirExprId,
        span: Span,
    ) -> Result<LocalId, LowerError> {
        let raw = self.lower_expr(index)?;
        Ok(self.bind_temp(raw, span))
    }

    /// Guard the bound index `idx` against `len`: a read continues only for
    /// `i < len`, a write only for `i <= len` and `i < capacity`, every test
    /// UNSIGNED so a negative index fails them too. Each failed test branches
    /// to the one refused block, which calls the live stdlib's
    /// `Bounds::read_past_length` / `Bounds::write_past_length` — a REAL
    /// CkLang raise, the `while<N>` guard's shape (`loop_lower`) — then the
    /// post-call check hands the raise to the enclosing `trap`s and `defer`s,
    /// and the fall-through Traps, because the callee always raises. On
    /// return the current block is the lawful path.
    ///
    /// An unarmed closure (no live `Bounds.ck`) is the honest
    /// [`LowerError::IndexUnguarded`] at `span`, never an unguarded read.
    pub(super) fn guarded_index(
        &mut self,
        idx: LocalId,
        len: ExprId,
        guard: IndexGuard,
        span: Span,
    ) -> Result<(), LowerError> {
        let target = match guard {
            IndexGuard::Read => self.bounds_facts.read_past_length_target(),
            IndexGuard::Write { .. } => self.bounds_facts.write_past_length_target(),
        };
        let target = target.ok_or(LowerError::IndexUnguarded(span))?;
        let refused = self.builder.create_block(span);
        match guard {
            IndexGuard::Read => self.pass_if(idx, ScalarBinOp::Lt, len, refused, span)?,
            IndexGuard::Write { capacity } => {
                self.pass_if(idx, ScalarBinOp::Le, len, refused, span)?;
                let capacity = self.len_const(capacity, span)?;
                self.pass_if(idx, ScalarBinOp::Lt, capacity, refused, span)?;
            }
        }
        let lawful = self.current;
        self.current = refused;
        let callee = self
            .builder
            .alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(target))), span);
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
        self.current = lawful;
        Ok(())
    }

    /// One test of a guard: continue in a fresh block when `idx op bound`
    /// holds, branch to `refused` when it does not.
    fn pass_if(
        &mut self,
        idx: LocalId,
        op: ScalarBinOp,
        bound: ExprId,
        refused: BlockId,
        span: Span,
    ) -> Result<(), LowerError> {
        let a = self.local_ref(idx, span);
        let ok = self.len_op(op, a, bound, span)?;
        let lawful = self.builder.create_block(span);
        self.builder.terminate(
            self.current,
            Terminator::Branch {
                cond: ok,
                then_block: lawful,
                else_block: refused,
            },
        );
        self.current = lawful;
        Ok(())
    }

    /// After a guarded store at `idx` into the list at `list`, whose length
    /// was `len` before it: the length becomes `len + (idx == len)`, one more
    /// on an append and the same on an overwrite, stored back into the
    /// descriptor. Straight-line, no branch: the truth word widened to the
    /// length's repr is the step (cells
    /// `list_appended_by_a_loop_carries_its_length`,
    /// `list_append_in_one_match_arm_carries_its_length`).
    pub(super) fn grow_on_append(
        &mut self,
        list: &Place,
        (idx, len): (LocalId, LocalId),
        span: Span,
    ) -> Result<(), LowerError> {
        let a = self.local_ref(idx, span);
        let b = self.len_ref(len, span);
        let at_end = self.len_op(ScalarBinOp::Eq, a, b, span)?;
        let truth = self.leaf_repr_of(self.builder.leaf_reprs().bool_leaf(), span)?;
        let step = self.builder.alloc(
            ExprKind::ScalarConvert {
                from: truth,
                to: self.len_repr(span)?,
                value: at_end,
            },
            span,
        );
        let word_ty = self.builder.word_ty();
        self.builder.record_type(step, word_ty);
        let a = self.len_ref(len, span);
        let grown = self.len_op(ScalarBinOp::Add, a, step, span)?;
        let offset = list.offset + self.len_word_offset(span)?;
        self.push_store(list.base, offset, grown, span);
        Ok(())
    }

    /// `a op b` at the length's repr, typed with what it answers: the truth
    /// word for a comparison, the length word for the add.
    pub(super) fn len_op(
        &mut self,
        op: ScalarBinOp,
        a: ExprId,
        b: ExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let ty = self.len_repr(span)?;
        let id = self
            .builder
            .alloc(ExprKind::ScalarOp { op, ty, a, b }, span);
        let answer = if op.is_comparison() {
            self.builder.bool_ty()
        } else {
            self.builder.word_ty()
        };
        self.builder.record_type(id, answer);
        Ok(id)
    }

    /// A length-word immediate `n`, at the length's repr and type.
    pub(super) fn len_const(&mut self, n: u32, span: Span) -> Result<ExprId, LowerError> {
        let ty = self.len_repr(span)?;
        let bits = i64::from(n);
        let id = self
            .builder
            .alloc(ExprKind::Const(ConstVal::Int { bits, ty }), span);
        let word_ty = self.builder.word_ty();
        self.builder.record_type(id, word_ty);
        Ok(id)
    }

    /// A fresh reference to the bound length word `len`, typed `usize`.
    pub(super) fn len_ref(&mut self, len: LocalId, span: Span) -> ExprId {
        let id = self.local_ref(len, span);
        let word_ty = self.builder.word_ty();
        self.builder.record_type(id, word_ty);
        id
    }

    /// The repr every length op runs at: the `usize` leaf's.
    fn len_repr(&self, span: Span) -> Result<LeafRepr, LowerError> {
        self.leaf_repr_of(self.builder.leaf_reprs().word_leaf(), span)
    }

    /// The settled repr of a well-known leaf. An unsettled snapshot has no
    /// width to lower a length at: the honest [`LowerError::ListLayout`].
    fn leaf_repr_of(&self, leaf: Option<TypeId>, span: Span) -> Result<LeafRepr, LowerError> {
        leaf.and_then(|id| self.builder.leaf_reprs().get(id))
            .ok_or(LowerError::ListLayout(span))
    }
}
