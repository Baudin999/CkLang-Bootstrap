//! The list tier's **length** — the guard every index passes and the word a
//! `let mut` list's appends grow. Split from `list_slot`, which is WHERE an
//! element is; this file is WHETHER the slot holds a value.
//!
//! **Capacity is not length** (owner ruling, 2026-09-29). A read `xs[i]` is
//! lawful only for `i < len`, a write `xs[i] with mut v` only for `i <= len`,
//! and a write at `len` appends. [`Lowering::guarded_index`] is the one guard
//! both take, and [`Lowering::grow_on_append`] is the append's length step.
//!
//! A `let mut` list's length is a hidden `let mut` word ([`MutList::len`]),
//! seeded with the literal's count ([`Lowering::declare_mut_list`]) and
//! rebound by the register law (`mut_lower`), so it threads through loop heads
//! and match merges like any mutable scalar. A whole-value read of the list
//! ([`Lowering::mut_list_value`]) composes its descriptor from the buffer and
//! that word's current backing, so a callee handed the list sees its appends.

use ck_hir::{ExprId as HirExprId, ItemRef, LocalId, Resolution};
use ck_span::Span;

use crate::floor_ir::{ExprId, ExprKind, ScalarBinOp, StmtKind, Terminator};

use super::{LowerError, Lowering};

/// A `let mut` list local's two moving parts: the buffer its elements live in
/// (reserved at the declared bound, never re-pointed) and the hidden `let mut`
/// key its LENGTH rides, so an append can grow it by the register law.
#[derive(Clone, Copy, Debug)]
pub(super) struct MutList {
    /// The synthetic local bound to the reserved buffer's base address.
    pub(super) buffer: LocalId,
    /// The hidden `let mut` key the length's current backing is found by.
    pub(super) len: LocalId,
}

/// Which side of the length a guard enforces: a read needs a written slot
/// (`i < len`), a write needs no hole below it (`i <= len`).
#[derive(Clone, Copy)]
pub(super) enum IndexGuard {
    Read,
    Write,
}

impl Lowering<'_> {
    /// Record `user` as a `let mut` list over `buffer`, its length a fresh
    /// hidden `let mut` key seeded with the literal's `count`.
    pub(super) fn declare_mut_list(
        &mut self,
        user: LocalId,
        buffer: LocalId,
        count: u32,
        span: Span,
    ) {
        let seed = self.int_const(i64::from(count), span);
        let len = self.fresh_local();
        self.declare_mut_word(len, seed, span);
        self.mut_lists.insert(user, MutList { buffer, len });
    }

    /// The current backing of a `let mut` list's hidden LENGTH key — the word
    /// its length guard compares against and its whole-value read carries.
    pub(super) fn mut_list_len(&mut self, list: MutList, span: Span) -> ExprId {
        let cur = self.mut_locals.backing(list.len);
        let id = self.local_ref(cur, span);
        let int_ty = self.builder.int_ty();
        self.builder.record_type(id, int_ty);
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

    /// Lower the index once, bind it, and guard it against `len`: a read
    /// continues only for `i < len`, a write only for `i <= len`, both
    /// compared UNSIGNED so a negative index is past the length too. The
    /// refused path calls the live stdlib's `Bounds::read_past_length` /
    /// `Bounds::write_past_length` — a REAL CkLang raise, the `while<N>`
    /// guard's shape (`loop_lower`) — then the post-call check hands the raise
    /// to the enclosing `trap`s and `defer`s, and the fall-through Traps,
    /// because the callee always raises. On return the current block is the
    /// lawful path. Returns the bound index local.
    ///
    /// An unarmed closure (no live `Bounds.ck`) is the honest
    /// [`LowerError::IndexUnguarded`], never an unguarded read.
    pub(super) fn guarded_index(
        &mut self,
        index: HirExprId,
        len: ExprId,
        guard: IndexGuard,
        span: Span,
    ) -> Result<LocalId, LowerError> {
        let (target, op) = match guard {
            IndexGuard::Read => (self.bounds_facts.read_past_length_target(), ScalarBinOp::Lt),
            IndexGuard::Write => (
                self.bounds_facts.write_past_length_target(),
                ScalarBinOp::Le,
            ),
        };
        let target = target.ok_or(LowerError::IndexUnguarded(self.hir.expr(index).span))?;
        let raw = self.lower_expr(index)?;
        let idx = self.bind_temp(raw, span);
        let a = self.local_ref(idx, span);
        let ok = self.builder.alloc(
            ExprKind::ScalarOp {
                op,
                ty: ck_hir::LeafRepr::unsigned_word(64),
                a,
                b: len,
            },
            span,
        );
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(ok, bool_ty);
        let lawful = self.builder.create_block(span);
        let refused = self.builder.create_block(span);
        self.builder.terminate(
            self.current,
            Terminator::Branch {
                cond: ok,
                then_block: lawful,
                else_block: refused,
            },
        );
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
        Ok(idx)
    }

    /// After a guarded store at `idx`: the list's length becomes `len + 1`
    /// when `idx == len` (an append) and stays `len` otherwise (an overwrite).
    /// A two-way branch into a join whose one block param is the new length,
    /// which the length key is repointed at — the register law's SSA rebind,
    /// so a loop or a merge downstream threads it like any `let mut` word.
    pub(super) fn grow_on_append(&mut self, list: MutList, idx: LocalId, span: Span) {
        let a = self.local_ref(idx, span);
        let b = self.mut_list_len(list, span);
        let at_end = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Eq,
                ty: ck_hir::LeafRepr::word_int(),
                a,
                b,
            },
            span,
        );
        let bool_ty = self.builder.bool_ty();
        self.builder.record_type(at_end, bool_ty);
        let grow = self.builder.create_block(span);
        let keep = self.builder.create_block(span);
        let join = self.builder.create_block(span);
        let next = self.fresh_local();
        self.builder.add_param(join, next);
        self.local_words.insert(next, 1);
        self.builder.terminate(
            self.current,
            Terminator::Branch {
                cond: at_end,
                then_block: grow,
                else_block: keep,
            },
        );
        let len = self.mut_list_len(list, span);
        let one = self.int_const(1, span);
        let grown = self.builder.alloc(
            ExprKind::ScalarOp {
                op: ScalarBinOp::Add,
                ty: ck_hir::LeafRepr::word_int(),
                a: len,
                b: one,
            },
            span,
        );
        self.builder.terminate(
            grow,
            Terminator::Jump {
                block: join,
                args: vec![grown],
            },
        );
        let same = self.mut_list_len(list, span);
        self.builder.terminate(
            keep,
            Terminator::Jump {
                block: join,
                args: vec![same],
            },
        );
        self.current = join;
        self.rebind_mut_word(list.len, next);
    }
}
