//! The list tier's **element slot** — the one address an element is reached
//! at, the read out of it, the write into it, and the binder that gives a list
//! local the element shape both of those consult. Split from `list_lower`,
//! which is construction: that file WRITES a buffer's bytes, this one names and
//! re-reads them.
//!
//! One address, two users. [`Lowering::element_address`] is
//! `position + i * stride` off the descriptor's address half, and an element
//! READ and an element STORE are both taken from it (the `xs[i].f` projection
//! is a read: a record element's value IS that address). That is why `xs[i]`
//! names one location in every position it appears in rather than two that
//! happen to agree.
//!
//! The read is four steps, each one place:
//!
//! 1. [`Lowering::index_receiver`] — WHICH receivers are list-shaped to the
//!    pass: a list literal (its buffer materialized there) or a list local,
//!    `let`-bound ([`Lowering::lower_let_list_binder`]) or a parameter
//!    (`seed_lists`). One classifier, so no two reads can disagree about what a
//!    list is. A receiver it does not recognize — the mock-region `List` fields
//!    (`s.items[i]`) — keeps the transitional
//!    [`ExprKind::Index`](crate::floor_ir::ExprKind::Index) node for the
//!    codegen-owned tier, whose global handles the pass cannot reach.
//! 2. `guarded_index` (`list_len`) — WHETHER the slot holds a value (below).
//! 3. `element_address` — WHERE the element is (above).
//! 4. [`Lowering::lower_element_read`] — WHAT the read at that address is, which
//!    is the element SHAPE's answer and not the index's: a scalar element is a
//!    `Load` of its repr, a **record** element IS the address (a record value is
//!    a frame base pointer, and the element's frame is laid out in place inside
//!    the buffer), an empty list has no element to address at all.
//!
//! **Capacity is not length** (owner ruling, 2026-09-29). A list has a
//! capacity (`size`, in its type) and a length (`len`, how many slots were
//! written). A read `xs[i]` is lawful only for `i < len`: a slot nobody wrote
//! holds no value, and a 0 read out of one is indistinguishable from a 0
//! someone stored, so it would hide the bug that caused it (Law 4). A write
//! `xs[i] with mut v` is lawful only for `i <= len`: below overwrites, at
//! appends and grows `len` by one, above would leave a hole of unwritten
//! slots. It is also lawful only for `i < size`: a full list has
//! `len == size`, and its append would land past the reservation (cell
//! `list_append_past_the_capacity_in_a_loop_raises`). Neither length is
//! known to the checker, so both refusals are run-time raises through the
//! live stdlib's `Bounds.ck`
//! (`IndexBound::ReadPastLength` / `IndexBound::WritePastLength`), the
//! `while<N>` guard's shape: an ordinary call, trappable, and untrapped it
//! crashes at the boundary. The compare is UNSIGNED, so a negative index is
//! past the length too. The capacity check (E0756, `ck_types`) sits beside
//! it: an index whose value the checker knows never reaches here outside
//! `0..size`.
//!
//! The **writable bounded collection** (D1, `plan.md` §1 / `gap_selfhost.md`)
//! is the write half. The mutability decides three things, and nothing
//! else about a list changes with it:
//!
//! - **the reservation.** An immutable list reserves its elements; a `let mut`
//!   list reserves its declared bound `N`, because every slot below `N` can be
//!   written. The element count remains the descriptor's `len` — the FILL
//!   LEVEL, a dynamic `0..=N`, distinct from the bound.
//! - **the length.** A `let mut` list's length is a hidden `let mut` word
//!   (`list_len::MutList`) threaded by the register law (`mut_lower`), because an
//!   append moves it. A whole-value read of the list composes its descriptor
//!   from the buffer and that word's current backing.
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

use super::list_len::IndexGuard;
use super::list_lower::{DESCRIPTOR_WORDS, ListShape};
use super::{LowerError, Lowering};

/// An index receiver, classified: the word its element addresses are taken
/// from, the word its length is read from, and the element shape.
struct Receiver {
    base: ExprId,
    len: ExprId,
    shape: ListShape,
}

impl Lowering<'_> {
    /// Lower an index-read `xs[i]`: off a list receiver the pass can classify
    /// ([`Self::index_receiver`]) it desugars to the length guard, the
    /// element's strided address and the read that address carries
    /// ([`Self::lower_element_read`]); off anything else (the mock-region
    /// `List` fields) it keeps the transitional [`ExprKind::Index`] node for
    /// the codegen-owned tier.
    pub(super) fn lower_index(
        &mut self,
        hid: HirExprId,
        receiver: HirExprId,
        index: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        if let Some(recv) = self.index_receiver(hid, receiver, span)? {
            return self.lower_element_read(hid, recv, index, span);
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

    /// The address and length words an index receiver is read through, plus
    /// the element shape it carries — the ONE place a `[]` receiver is
    /// classified, so no read can recognize a receiver another read does not.
    ///
    /// Off a list **literal** the buffer is materialized here and a descriptor
    /// composed over it; off a `let`-bound or parameter list **local** (LC4, the
    /// list twin of a record local) the value is the local's descriptor, with
    /// the element shape it recorded. Either way both words come off that
    /// descriptor VALUE the one way ([`Self::descriptor_words`]). A `let mut`
    /// list local is read off its parts instead: its buffer, and its length's
    /// current backing, which an append may have grown past the descriptor it
    /// was bound to. `None` for any other receiver — the mock-region `List`
    /// fields, whose read stays transitional.
    fn index_receiver(
        &mut self,
        hid: HirExprId,
        receiver: HirExprId,
        span: Span,
    ) -> Result<Option<Receiver>, LowerError> {
        if matches!(self.hir.expr(receiver).kind, hir::ExprKind::List { .. }) {
            let (buffer, count, shape) = self.lower_list_literal(receiver)?;
            let list = self.list_descriptor((buffer, count), span)?;
            let (base, len) = self.descriptor_words(hid, list, span)?;
            return Ok(Some(Receiver { base, len, shape }));
        }
        let hir::ExprKind::Ref(hir::Resolution::Local(local)) = self.hir.expr(receiver).kind else {
            return Ok(None);
        };
        let Some(shape) = self.list_locals.get(&local).cloned() else {
            return Ok(None);
        };
        if let Some(list) = self.mut_lists.get(&local).copied() {
            let base = self.local_ref(list.buffer, span);
            let len = self.mut_list_len(list, span);
            return Ok(Some(Receiver { base, len, shape }));
        }
        let list = self.local_ref(local, span);
        self.record_type(list, receiver);
        let (base, len) = self.descriptor_words(hid, list, span)?;
        Ok(Some(Receiver { base, len, shape }))
    }

    /// Emit an index-read `xs[i]` off a classified receiver. The index is
    /// guarded against the length first (`guarded_index`, `list_len`), then the
    /// element's strided address is [`Self::element_address`]; what the read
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
        recv: Receiver,
        index: HirExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let Receiver { base, len, shape } = recv;
        if matches!(shape, ListShape::Empty) {
            return Err(LowerError::ListLayout(span));
        }
        let idx = self.bind_index(index, span)?;
        self.guarded_index(idx, len, IndexGuard::Read, span)?;
        let address = self.element_address(base, idx, (shape.stride(), span));
        let id = match shape {
            ListShape::Scalar(repr) => self.builder.alloc(
                ExprKind::Load {
                    addr: address,
                    offset: 0,
                    repr,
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
    /// the receiver's address word. The one address an element READ, an
    /// element STORE and the `xs[i].f` projection are all taken from, so
    /// `xs[i]` names one location in every position it appears in.
    /// `shape` is `(the element stride, the read's span)`.
    fn element_address(&mut self, base: ExprId, idx: LocalId, shape: (u32, Span)) -> ExprId {
        let (stride, span) = shape;
        let index = self.local_ref(idx, span);
        self.builder.alloc(
            ExprKind::Offset {
                base,
                index,
                stride,
            },
            span,
        )
    }

    /// The **address and length words** of a flat descriptor value — its first
    /// two declared components, the one an element `Offset` is taken from and
    /// the one its length guard compares against. Materializes the flat value
    /// into a frame and loads both slots back out: the same flat→frame bridge
    /// the rep read `v.value` takes (`newtype_lower`), so there is one way to
    /// reach a descriptor's words and this is it.
    ///
    /// Positional, not by name: the declaration's first component is the
    /// address and its second the length, and the pass reads the slots the
    /// layout put there.
    fn descriptor_words(
        &mut self,
        hid: HirExprId,
        value: ExprId,
        span: Span,
    ) -> Result<(ExprId, ExprId), LowerError> {
        let Some(ValueRepr::Flat(layout)) = self.floor_repr(value) else {
            return Err(LowerError::ListLayout(span));
        };
        let [position, len, ..] = layout.fields.as_slice() else {
            return Err(LowerError::ListLayout(span));
        };
        let (position, len) = (position.clone(), len.clone());
        let base = self.bind_frame_base(hid, layout.size, span);
        self.push_store(base, 0, value, span);
        let load = |this: &mut Self, slot: crate::layout::FieldSlot| {
            let addr = this.local_ref(base, span);
            this.builder.alloc(
                ExprKind::Load {
                    addr,
                    offset: slot.offset,
                    repr: slot.repr,
                },
                span,
            )
        };
        let address = load(self, position);
        let len = load(self, len);
        Ok((address, len))
    }

    /// Bind `let local = [ … ]`: materialize the list literal's buffer, bind
    /// the local to its `(position, len)` descriptor, and record the element
    /// shape on the local (the list twin of a record local, `record_lower`) so
    /// a later `local[i]` desugars off it.
    pub(super) fn lower_let_list_binder(
        &mut self,
        local: LocalId,
        value: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        self.bind_list_local(local, value, None, span).map(|_| ())
    }

    /// Bind `let mut local: List<T, N> = [ … ]` — the D1 door.
    ///
    /// Identical to the immutable binder but for what the mutability decides
    /// (see the module header): the buffer reserves the declared bound `N`,
    /// and the caller (`mut_lower`) records the local as a MUTABLE list over
    /// the returned `(buffer, count)`, its length seeded with the count, so
    /// `local[i] with mut …` may aim at it. A missing bound reserves the
    /// literal's count, which is what an unannotated binder's synthesized
    /// `List<T, count>` already says.
    pub(super) fn lower_let_mut_list_binder(
        &mut self,
        local: LocalId,
        value: HirExprId,
        bound: Option<u32>,
        span: Span,
    ) -> Result<(LocalId, u32), LowerError> {
        self.bind_list_local(local, value, bound, span)
    }

    /// The one list-local binding: materialize the literal's buffer over
    /// `reserve` slots, with every element coerced into the element type the
    /// binder's slot WROTE, bind the local to the `(position, len)`
    /// descriptor, and record the element shape so `local[i]` desugars off it.
    /// The shape recorded here and the one `seed_lists` reads off the binder's
    /// type are then the same shape, which is what lets the list cross a `let`
    /// or a `fn` result and still be read at the stride it was written at.
    /// Returns the buffer local and the literal's element count.
    fn bind_list_local(
        &mut self,
        local: LocalId,
        value: HirExprId,
        reserve: Option<u32>,
        span: Span,
    ) -> Result<(LocalId, u32), LowerError> {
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
        Ok((buffer, count))
    }

    /// Lower `xs[i] with mut e` over a **`let mut` list local**: the write
    /// guard (`i <= len` and `i < size`, `guarded_index` in `list_len`), the
    /// element's strided address, one [`crate::floor_ir::ExprKind::Store`] of
    /// the value's word(s) — the index twin of the record field path's
    /// in-place store (`mut_lower`) — and, when `i == len`, the append's grown
    /// length (`grow_on_append`, `list_len`).
    ///
    /// The order is source order, then the check: the index is evaluated and
    /// bound, then the value is evaluated and bound, then the length is read,
    /// then the guard runs, then the store. Either operand may append to the
    /// same list (a block), so the length is read only after both, and the
    /// value is bound so none of it runs after the guard (cell
    /// `list_store_evaluates_its_index_then_its_value`).
    ///
    /// The address is [`Lowering::element_address`], the same arithmetic the
    /// index-READ takes, so a store and a read of `xs[i]` name the one location
    /// by construction. Scalar elements this slice: a record element would need
    /// the per-field store the literal writer already does, which is the wide-
    /// element slice — an honest [`LowerError::ListLayout`], never a guess.
    pub(super) fn store_list_element(
        &mut self,
        hid: HirExprId,
        local: LocalId,
        index: HirExprId,
        value: HirExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        self.reject_payload_value(value)?;
        let shape = self
            .list_locals
            .get(&local)
            .cloned()
            .ok_or(LowerError::ListLayout(span))?;
        if !matches!(shape, ListShape::Scalar(_)) {
            return Err(LowerError::ListLayout(span));
        }
        let list = self
            .mut_lists
            .get(&local)
            .copied()
            .ok_or(LowerError::ListLayout(span))?;
        let idx = self.bind_index(index, span)?;
        let stored = self.lower_mut_init(value, None, span)?;
        let stored_ty = self.builder.type_of(stored).cloned();
        let stored = self.bind_temp(stored, span);
        let len = self.mut_list_len(list, span);
        let guard = IndexGuard::Write {
            capacity: list.capacity,
        };
        self.guarded_index(idx, len, guard, span)?;
        let base = self.local_ref(list.buffer, span);
        let address = self.element_address(base, idx, (shape.stride(), span));
        let stored = self.local_ref(stored, span);
        if let Some(ty) = stored_ty {
            self.builder.record_type(stored, ty);
        }
        self.push_store_at(address, 0, stored, span);
        self.grow_on_append(list, idx, span)?;
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        Ok(dummy)
    }
}
