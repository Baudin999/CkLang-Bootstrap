//! The **writable bounded collection** (D1, `plan.md` §1 / `gap_selfhost.md`) —
//! how a list local is BOUND and how its elements are WRITTEN. Split from
//! `list_lower`, which keeps construction, the index-read, and the element
//! addressing both halves share.
//!
//! The mutability decides exactly two things, and nothing else about a list
//! changes with it:
//!
//! - **the reservation.** An immutable list reserves its elements; a `let mut`
//!   list reserves its declared bound `N`, because every slot below `N` can be
//!   written. The element count remains the descriptor's `len` — the FILL
//!   LEVEL, a dynamic `0..=N`, distinct from the bound.
//! - **the mutation target.** `xs[i] with mut e` is the ONE mutation operator
//!   (docs/syntax.md · "Mutation: `with` and `with mut`") aimed at the INDEX
//!   projection, exactly as `w.a with mut e` aims it at a field path. No new
//!   operator and no second spelling exists (Law 2), and a store into a plain
//!   `let` list is the same [`LowerError::WithMutTarget`] an immutable
//!   record's field path gets.
//!
//! This is also the lowering door for the WIDE mutable local: a `let mut`
//! whose value lives in MEMORY rather than in the threaded register the
//! one-word law gives a scalar (`mut_lower`). Records already had their own
//! frame path; `String` and records-by-value join through this same shape in
//! their own slices — neither is implemented here.

use ck_hir::{ExprId as HirExprId, LocalId};
use ck_span::Span;

use crate::floor_ir::{ExprId, LetBinding, StmtKind};

use super::list_lower::{DESCRIPTOR_WORDS, ListShape};
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Bind `let local = [ … ]`: materialize the list literal's buffer, bind
    /// the local to its `(position, len)` descriptor, and record the element
    /// shape on the local (the list twin of a record local, `record_lower`) so
    /// a later `local[i]` desugars off it. The bare-root mock `state {}` list
    /// keeps its transitional node, but that is a body root, never a `let`
    /// initializer.
    pub(super) fn lower_let_list_binder(
        &mut self,
        local: LocalId,
        value: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        self.bind_list_local(local, value, None, span)
    }

    /// Bind `let mut local: List<T, N> = [ … ]` — the D1 door.
    ///
    /// Identical to the immutable binder but for the two things the mutability
    /// decides (see the module header): the buffer reserves the declared bound
    /// `N`, and the local is recorded as a MUTABLE list so `local[i] with mut
    /// …` may aim at it. A missing bound reserves the literal's count, which is
    /// what an unannotated binder's synthesized `List<T, count>` already says.
    pub(super) fn lower_let_mut_list_binder(
        &mut self,
        local: LocalId,
        value: HirExprId,
        bound: Option<u32>,
        span: Span,
    ) -> Result<(), LowerError> {
        self.bind_list_local(local, value, bound, span)
    }

    /// The one list-local binding: materialize the literal's buffer over
    /// `reserve` slots, bind the local to the `(position, len)` descriptor, and
    /// record the element shape so `local[i]` desugars off it.
    fn bind_list_local(
        &mut self,
        local: LocalId,
        value: HirExprId,
        reserve: Option<u32>,
        span: Span,
    ) -> Result<(), LowerError> {
        let (buffer, count, shape) = self.lower_list_buffer(value, reserve)?;
        let descriptor = self.list_descriptor((buffer, count), span)?;
        self.record_type(descriptor, value);
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::Simple(Some(local)),
                value: descriptor,
            },
            span,
        );
        self.list_locals.insert(local, shape);
        self.local_words.insert(local, DESCRIPTOR_WORDS);
        Ok(())
    }

    /// Lower `xs[i] with mut e` over a **`let mut` list local**: the element's
    /// strided address + one [`crate::floor_ir::ExprKind::Store`] of the
    /// value's word(s) — the index twin of the record field path's in-place
    /// store (`mut_lower`).
    ///
    /// The address is [`Lowering::element_address`], the same arithmetic the
    /// index-READ takes, so a store and a read of `xs[i]` name the one location
    /// by construction. Scalar elements this slice: a record element would need
    /// the per-field store the literal writer already does, which is the wide-
    /// element slice — an honest [`LowerError::ListLayout`], never a guess.
    /// `target` is `(the indexed receiver, the index expression)`.
    pub(super) fn store_list_element(
        &mut self,
        hid: HirExprId,
        local: LocalId,
        target: (HirExprId, HirExprId),
        value: HirExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (receiver, index) = target;
        self.reject_payload_value(value)?;
        let shape = self
            .list_locals
            .get(&local)
            .cloned()
            .ok_or(LowerError::ListLayout(span))?;
        if !matches!(shape, ListShape::Scalar(_)) {
            return Err(LowerError::ListLayout(span));
        }
        let list = self.local_ref(local, span);
        self.record_type(list, receiver);
        let address = self.element_address(hid, list, index, (shape.stride(), span))?;
        let value_id = self.lower_mut_init(value, None, span)?;
        self.push_store_at(address, 0, value_id, span);
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }
}
