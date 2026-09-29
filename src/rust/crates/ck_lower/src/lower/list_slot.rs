//! The list tier's **element slot** — the one address an element is reached
//! at, the read out of it, the write into it, and the binder that gives a list
//! local the element shape both of those consult. Split from `list_lower`,
//! which is construction: that file WRITES a buffer's bytes, this one names and
//! re-reads them.
//!
//! One address, three users. [`Lowering::element_address`] is
//! `position + i * stride` off the descriptor's address half, and an element
//! READ, an element STORE, and the `xs[i].f` projection are all taken from it —
//! which is why `xs[i]` names one location in every position it appears in
//! rather than three that happen to agree.
//!
//! The read is three steps, each one place:
//!
//! 1. [`Lowering::index_receiver`] — WHICH receivers are list-shaped to the
//!    pass: a list literal (its buffer materialized there) or a list local,
//!    `let`-bound ([`Lowering::lower_let_list_binder`]) or a parameter
//!    (`seed_lists`). One classifier, so no two reads can disagree about what a
//!    list is. A receiver it does not recognize — the mock-region `List` fields
//!    (`s.items[i]`) — keeps the transitional
//!    [`ExprKind::Index`](crate::floor_ir::ExprKind::Index) node for the
//!    codegen-owned tier, whose global handles the pass cannot reach.
//! 2. `element_address` — WHERE the element is (above).
//! 3. [`Lowering::lower_element_read`] — WHAT the read at that address is, which
//!    is the element SHAPE's answer and not the index's: a scalar element is a
//!    `Load` of its repr, a **record** element IS the address (a record value is
//!    a frame base pointer, and the element's frame is laid out in place inside
//!    the buffer), an empty list has no element to address at all.
//!
//! The **writable bounded collection** (D1, `plan.md` §1 / `gap_selfhost.md`)
//! is the write half. The mutability decides exactly two things, and nothing
//! else about a list changes with it:
//!
//! - **the reservation.** An immutable list reserves its elements; a `let mut`
//!   list reserves its declared bound `N`, because every slot below `N` can be
//!   written. The element count remains the descriptor's `len` — the FILL
//!   LEVEL, a dynamic `0..=N`, distinct from the bound.
//! - **the mutation target.** `xs[i] with mut e` is the ONE mutation operator
//!   (docs/syntax.md · "Mutation: `with` and `with mut`") aimed at the INDEX
//!   projection, exactly as `w.a with mut e` aims it at a field path. No new
//!   operator and no second spelling exists (Law 2), and a store into a plain
//!   `let` list is the same [`LowerError::WithMutTarget`] an immutable record's
//!   field path gets.
//!
//! This is also the lowering door for the WIDE mutable local: a `let mut`
//! whose value lives in MEMORY rather than in the threaded register the
//! one-word law gives a scalar (`mut_lower`). Records already had their own
//! frame path; `String` and records-by-value join through this same shape in
//! their own slices — neither is implemented here.

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;

use crate::floor_ir::{ExprId, ExprKind, LetBinding, StmtKind};
use crate::layout::ValueRepr;

use super::list_lower::{DESCRIPTOR_WORDS, ListShape};
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Lower an index-read `xs[i]`: off a list receiver the pass can classify
    /// ([`Self::index_receiver`]) it desugars to the element's strided address
    /// and the read that address carries ([`Self::lower_element_read`]); off
    /// anything else (the mock-region `List` fields) it keeps the transitional
    /// [`ExprKind::Index`] node for the codegen-owned tier.
    pub(super) fn lower_index(
        &mut self,
        hid: HirExprId,
        receiver: HirExprId,
        index: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        if let Some((list, shape)) = self.index_receiver(receiver, span)? {
            return self.lower_element_read(hid, (list, &shape), index, span);
        }
        // Any other receiver (the mock-region `List` fields) keeps the
        // transitional [`ExprKind::Index`] node for the codegen-owned tier.
        let kind = ExprKind::Index {
            receiver: self.lower_expr(receiver)?,
            index: self.lower_expr(index)?,
        };
        let id = self.builder.alloc(kind, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// The descriptor VALUE an index receiver is read through, plus the element
    /// shape it carries — the ONE place a `[]` receiver is classified, so no
    /// read can recognize a receiver another read does not.
    ///
    /// Off a list **literal** the buffer is materialized here and a descriptor
    /// composed over it; off a `let`-bound or parameter list **local** (LC4, the
    /// list twin of a record local) the value is the local's descriptor, with
    /// the element shape it recorded. Either way what reaches the index is a
    /// descriptor VALUE, and its address half is projected the one way.
    /// `None` for any other receiver — the mock-region `List` fields, whose read
    /// stays transitional.
    fn index_receiver(
        &mut self,
        receiver: HirExprId,
        span: Span,
    ) -> Result<Option<(ExprId, ListShape)>, LowerError> {
        if matches!(self.hir.expr(receiver).kind, hir::ExprKind::List { .. }) {
            let (buffer, count, shape) = self.lower_list_literal(receiver)?;
            let list = self.list_descriptor((buffer, count), span)?;
            return Ok(Some((list, shape)));
        }
        if let hir::ExprKind::Ref(hir::Resolution::Local(local)) = &self.hir.expr(receiver).kind
            && let Some(shape) = self.list_locals.get(local).cloned()
        {
            let list = self.local_ref(*local, span);
            self.record_type(list, receiver);
            return Ok(Some((list, shape)));
        }
        Ok(None)
    }

    /// Emit an index-read `xs[i]` off a descriptor value + its element shape.
    /// The element's strided address is [`Self::element_address`]; what the read
    /// AT that address is comes from the element's shape:
    ///
    /// - a **scalar** (or `String`) element is a [`ExprKind::Load`] of its repr
    ///   — the value is the word(s) at the address;
    /// - a **record** element IS the address. A record value in this IR is a
    ///   frame base pointer ([`Crossing::ByRef`]) and the element's frame is
    ///   already laid out in place inside the buffer, so the strided address is
    ///   the value — no copy, the same in-place law a nested record field read
    ///   obeys. Typed with the read's own checked type, it classifies back as a
    ///   `ValueRepr::Record` and flows through every record position the pass
    ///   already has: `xs[i].f` projects off it, `let n = xs[i]` binds it,
    ///   `f(xs[i])` hands it over as the one base word.
    /// - an **empty** list has no element at any index, so there is nothing to
    ///   address — honest, exactly what codegen rejected pre-LC4.
    fn lower_element_read(
        &mut self,
        hid: HirExprId,
        list: (ExprId, &ListShape),
        index: HirExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (list, shape) = list;
        if matches!(shape, ListShape::Empty) {
            return Err(LowerError::ListLayout(span));
        }
        let address = self.element_address(hid, list, index, (shape.stride(), span))?;
        let id = match shape {
            ListShape::Scalar(repr) => self.builder.alloc(
                ExprKind::Load {
                    addr: address,
                    offset: 0,
                    repr: repr.clone(),
                },
                span,
            ),
            ListShape::Record(_) => address,
            ListShape::Empty => return Err(LowerError::ListLayout(span)),
        };
        self.record_type(id, hid);
        Ok(id)
    }

    /// `position + index * stride` — the indexed element's base address, off
    /// the list descriptor's address half ([`Self::descriptor_address`]). The
    /// one address an element READ, an element STORE and the `xs[i].f`
    /// projection are all taken from, so `xs[i]` names one location in every
    /// position it appears in.
    /// `shape` is `(the element stride, the read's span)`.
    pub(super) fn element_address(
        &mut self,
        hid: HirExprId,
        list: ExprId,
        index: HirExprId,
        shape: (u32, Span),
    ) -> Result<ExprId, LowerError> {
        let (stride, span) = shape;
        let base = self.descriptor_address(hid, list, span)?;
        let idx = self.lower_expr(index)?;
        Ok(self.builder.alloc(
            ExprKind::Offset {
                base,
                index: idx,
                stride,
            },
            span,
        ))
    }

    /// The **address half** of a flat descriptor value — its first declared
    /// component, the one an element `Offset` is taken from. Materializes the
    /// flat value into a frame and loads the slot back out: the same flat→frame
    /// bridge the rep read `v.value` takes (`newtype_lower`), so there is one
    /// way to reach a descriptor's words and this is it.
    ///
    /// Positional, not by name: the declaration's first component is the
    /// address, and the pass reads the slot the layout put there.
    fn descriptor_address(
        &mut self,
        hid: HirExprId,
        value: ExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let Some(ValueRepr::Flat(layout)) = self.floor_repr(value) else {
            return Err(LowerError::ListLayout(span));
        };
        let slot = layout
            .fields
            .first()
            .cloned()
            .ok_or(LowerError::ListLayout(span))?;
        let base = self.bind_frame_base(hid, layout.size, span);
        self.push_store(base, 0, value, span);
        let addr = self.local_ref(base, span);
        Ok(self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: slot.offset,
                repr: slot.repr,
            },
            span,
        ))
    }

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
    /// `reserve` slots, with every element coerced into the element type the
    /// binder's slot WROTE, bind the local to the `(position, len)`
    /// descriptor, and record the element shape so `local[i]` desugars off it.
    /// The shape recorded here and the one `seed_lists` reads off the binder's
    /// type are then the same shape, which is what lets the list cross a `let`
    /// or a `fn` result and still be read at the stride it was written at.
    fn bind_list_local(
        &mut self,
        local: LocalId,
        value: HirExprId,
        reserve: Option<u32>,
        span: Span,
    ) -> Result<(), LowerError> {
        let slot_elem = self
            .types
            .locals
            .get(&local)
            .and_then(|ty| self.list_element_ty(ty));
        let (buffer, count, shape) = self.lower_list_buffer(value, (reserve, slot_elem))?;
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
