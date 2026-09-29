//! The list tier's **length** — the guard every index passes and the word a
//! `let mut` list's appends grow. Split from `list_slot`, which is WHERE an
//! element is; this file is WHETHER the slot holds a value.
//!
//! **Capacity is not length** (owner ruling, 2026-09-29). A read `xs[i]` is
//! lawful only for `i < len`, a write `xs[i] with mut v` only for `i <= len`
//! and `i < capacity`, and a write at `len` appends. [`Lowering::guarded_index`]
//! is the one guard both take, and [`Lowering::grow_on_append`] is the
//! append's length step.
//!
//! A `let mut` list's length is a hidden `let mut` word ([`MutList::len`]),
//! seeded with the literal's count ([`Lowering::declare_mut_list`]) and
//! rebound by the register law (`mut_lower`), so it threads through loop heads
//! and match merges like any mutable scalar. A whole-value read of the list
//! ([`Lowering::mut_list_value`]) composes its descriptor from the buffer and
//! that word's current backing, so a callee handed the list sees its appends.
//!
//! Every length word is the floor's `usize` (ruling R4, `redesign_lists.md`):
//! its repr is the one every length op runs at, unsigned so a negative index
//! compares past the length and the capacity, and its type is the one each
//! length word records. Both are read off the settled leaf snapshot, never
//! spelled here.

use ck_hir::{ExprId as HirExprId, ItemRef, LeafRepr, LocalId, Resolution, TypeId};
use ck_span::Span;

use crate::floor_ir::{BlockId, ConstVal, ExprId, ExprKind, ScalarBinOp, StmtKind, Terminator};

use super::{LowerError, Lowering};

/// A `let mut` list local's moving parts: the buffer its elements live in
/// (reserved at the declared bound, never re-pointed), how many slots that
/// reservation holds, and the hidden `let mut` key its LENGTH rides, so an
/// append can grow it by the register law.
#[derive(Clone, Copy, Debug)]
pub(super) struct MutList {
    /// The synthetic local bound to the reserved buffer's base address.
    pub(super) buffer: LocalId,
    /// The slots the buffer reserves — the binder's declared `N`, the most
    /// the length may reach (Law 1, a number computed from source).
    pub(super) capacity: u32,
    /// The hidden `let mut` key the length's current backing is found by.
    pub(super) len: LocalId,
}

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
    /// Record `user` as a `let mut` list over `buffer`, which reserves
    /// `capacity` slots, its length a fresh hidden `let mut` key seeded with
    /// the literal's `count`.
    pub(super) fn declare_mut_list(
        &mut self,
        user: LocalId,
        (buffer, capacity): (LocalId, u32),
        count: u32,
        span: Span,
    ) -> Result<(), LowerError> {
        let seed = self.len_const(count, span)?;
        let len = self.fresh_local();
        self.declare_mut_word(len, seed, span);
        self.mut_lists.insert(
            user,
            MutList {
                buffer,
                capacity,
                len,
            },
        );
        Ok(())
    }

    /// The current backing of a `let mut` list's hidden LENGTH key — the word
    /// its length guard compares against and its whole-value read carries.
    pub(super) fn mut_list_len(&mut self, list: MutList, span: Span) -> ExprId {
        let cur = self.mut_locals.backing(list.len);
        let id = self.local_ref(cur, span);
        let word_ty = self.builder.word_ty();
        self.builder.record_type(id, word_ty);
        id
    }

    /// A whole-value read of a `let mut` list local: the `(position, len)`
    /// descriptor over its buffer with its length's CURRENT backing, so an
    /// append the list has seen is in every value read of it afterwards.
    pub(super) fn mut_list_value(
        &mut self,
        hid: HirExprId,
        local: LocalId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let list = self
            .mut_lists
            .get(&local)
            .copied()
            .ok_or(LowerError::ListLayout(span))?;
        let len = self.mut_list_len(list, span);
        let value = self.list_descriptor_of(list.buffer, len, span)?;
        self.record_type(value, hid);
        Ok(value)
    }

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

    /// After a guarded store at `idx`: the list's length becomes
    /// `len + (idx == len)`, one more on an append and the same on an
    /// overwrite. Straight-line, no branch: the truth word widened to the
    /// length's repr is the step. The length key is rebound to the result by
    /// the register law, so a loop or a merge downstream threads it like any
    /// `let mut` word (cells `list_appended_by_a_loop_carries_its_length`,
    /// `list_append_in_one_match_arm_carries_its_length`).
    pub(super) fn grow_on_append(
        &mut self,
        list: MutList,
        idx: LocalId,
        span: Span,
    ) -> Result<(), LowerError> {
        let len = self.mut_list_len(list, span);
        let len = self.bind_temp(len, span);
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
        let next = self.bind_temp(grown, span);
        self.rebind_mut_word(list.len, next);
        Ok(())
    }

    /// `a op b` at the length's repr, typed with what it answers: the truth
    /// word for a comparison, the length word for the add.
    fn len_op(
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
    fn len_const(&mut self, n: u32, span: Span) -> Result<ExprId, LowerError> {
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
    fn len_ref(&mut self, len: LocalId, span: Span) -> ExprId {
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
