//! The list tier's **element slot** — the descriptor words a list is read
//! through, the one address an element is reached at, the read out of it and
//! the write into it. Split from `list_lower`, which lays buffers out and
//! fills them.
//!
//! **One receiver, chosen by type** (`redesign_lists.md` V1). Any expression
//! of list type reads through here: a local, a parameter, a literal, a call's
//! result (`make()[1]`), a record field (`g.xs[2]`), an element of another
//! list (`xss[1][0]`), actor state (`c.xs[0]`). A receiver that is a place
//! (`place`) is read where it lies; any other is a value whose two words are
//! bound into a frame first. Either way the descriptor sits at a [`Place`],
//! and its words are read the one way ([`Lowering::descriptor_position`],
//! [`Lowering::descriptor_len`]).
//!
//! **One address.** [`Lowering::element_address`] is `position + i × stride`,
//! and a read, a store and an element step of a place path are all taken from
//! it, so `xs[i]` names one location in every position it appears in.
//!
//! **The order is the source's, then the check.** A read evaluates its
//! receiver, then its index, then reads the length and guards (cell
//! `list_store_evaluates_its_index_then_its_value` pins the store's twin): an
//! index that appends to the very list it indexes is counted.
//!
//! **Capacity is not length** (owner ruling, 2026-09-29). A read `xs[i]` is
//! lawful only for `i < len`; a write `xs[i] with mut v` only for `i <= len`
//! and `i < size`, and a write at `len` appends (`list_len`).

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;

use crate::floor_ir::{ExprId, ExprKind};

use super::list_len::IndexGuard;
use super::list_lower::{ElemRead, ListLayout};
use super::place::Place;
use super::{LowerError, Lowering};

/// The descriptor row's components, by position: the declaration's first word
/// is the buffer's address and its second the length (`Types.ck`,
/// `newtype List<T, size: Size> = (| position: usize, len: usize |)`).
/// `descriptor_row` refuses a declaration of any other width.
const POSITION_WORD: usize = 0;
const LEN_WORD: usize = 1;
pub(super) const DESCRIPTOR_WORDS: usize = 2;

impl Lowering<'_> {
    /// Where the list `hid`'s descriptor sits, its layout, and whether that is
    /// the place the list itself lives at (so a list read out of it must be
    /// copied, ruling R3) rather than a frame its value was bound into.
    pub(super) fn list_receiver(
        &mut self,
        hid: HirExprId,
    ) -> Result<(Place, ListLayout, bool), LowerError> {
        let span = self.hir.expr(hid).span;
        if let Some(place) = self.place_of(hid)? {
            let layout = self.list_layout(&place.ty, span)?;
            return Ok((place, layout, true));
        }
        let layout = self.list_layout_of(hid)?;
        let value = self.lower_expr(hid)?;
        let place = self.spill_list(value, span)?;
        Ok((place, layout, false))
    }

    /// The buffer address word of the descriptor at `list`.
    pub(super) fn descriptor_position(
        &mut self,
        list: &Place,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        self.descriptor_word(list, POSITION_WORD, span)
    }

    /// The length word of the descriptor at `list`.
    pub(super) fn descriptor_len(
        &mut self,
        list: &Place,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        self.descriptor_word(list, LEN_WORD, span)
    }

    /// The byte offset of the length word within a descriptor.
    pub(super) fn len_word_offset(&self, span: Span) -> Result<u32, LowerError> {
        let row = self.descriptor_row(span)?;
        row.fields
            .get(LEN_WORD)
            .map(|slot| slot.offset)
            .ok_or(LowerError::ListLayout(span))
    }

    /// Load component `k` of the descriptor at `list`, typed `usize`.
    fn descriptor_word(
        &mut self,
        list: &Place,
        k: usize,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let row = self.descriptor_row(span)?;
        let slot = row.fields.get(k).ok_or(LowerError::ListLayout(span))?;
        let addr = self.place_base(list, span);
        let id = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: list.offset + slot.offset,
                repr: slot.repr.clone(),
            },
            span,
        );
        let word = self.builder.word_ty();
        self.builder.record_type(id, word);
        Ok(id)
    }

    /// `position + index × stride` for the list at `list`, bound to a local.
    pub(super) fn element_address(
        &mut self,
        list: &Place,
        index: LocalId,
        layout: &ListLayout,
        span: Span,
    ) -> Result<LocalId, LowerError> {
        let base = self.descriptor_position(list, span)?;
        let base = self.bind_temp(base, span);
        Ok(self.strided(base, index, layout.stride, span))
    }

    /// The element at slot `index` of the list at `list`, read unguarded: a
    /// record element is its address, anything else its words loaded there.
    /// For a walk that stays below the length by construction (`loop_lower`).
    pub(super) fn element_at(
        &mut self,
        list: &Place,
        index: LocalId,
        layout: &ListLayout,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let addr = self.element_address(list, index, layout, span)?;
        Ok(self.element_read(addr, layout, span))
    }

    /// `base + index × stride`, bound to a local.
    pub(super) fn strided(
        &mut self,
        base: LocalId,
        index: LocalId,
        stride: u32,
        span: Span,
    ) -> LocalId {
        let base = self.local_ref(base, span);
        let index = self.local_ref(index, span);
        let addr = self.builder.alloc(
            ExprKind::Offset {
                base,
                index,
                stride,
            },
            span,
        );
        self.bind_scalar(addr, span)
    }

    /// What reading the element at `addr` yields — the element SHAPE's answer.
    fn element_read(&mut self, addr: LocalId, layout: &ListLayout, span: Span) -> ExprId {
        let at = self.local_ref(addr, span);
        match &layout.read {
            ElemRead::Words(repr) => self.builder.alloc(
                ExprKind::Load {
                    addr: at,
                    offset: 0,
                    repr: repr.clone(),
                },
                span,
            ),
            ElemRead::InPlace(_) => at,
        }
    }

    /// Lower an index read `xs[i]` off any list-typed receiver: the length
    /// guard, the element's address, the read there. A list element read out
    /// of a place is copied (ruling R3), as every whole value read out of one
    /// is.
    pub(super) fn lower_index(
        &mut self,
        hid: HirExprId,
        receiver: HirExprId,
        index: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let (list, layout, in_place) = self.list_receiver(receiver)?;
        let idx = self.bind_index(index, span)?;
        let len = self.descriptor_len(&list, span)?;
        self.guarded_index(idx, len, IndexGuard::Read, span)?;
        let addr = self.element_address(&list, idx, &layout, span)?;
        if in_place && self.is_list_ty(&layout.elem) {
            let element = Place {
                base: addr,
                offset: 0,
                ty: layout.elem.clone(),
            };
            return self.read_place(hid, &element);
        }
        let id = self.element_read(addr, &layout, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Lower `xs[i] with mut v` over a list place: the write guard (`i <= len`
    /// and `i < size`), the element's address, the store, and — when `i` was
    /// the length — the append's grown length (`list_len`). The index is
    /// evaluated, then the value, then the length is read and guarded, then
    /// the store lands (cell `list_store_evaluates_its_index_then_its_value`).
    /// A receiver that is no place — an immutable binding, a call's result —
    /// is the honest [`LowerError::WithMutTarget`].
    pub(super) fn store_list_element(
        &mut self,
        hid: HirExprId,
        receiver: HirExprId,
        index: HirExprId,
        value: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let Some(list) = self.place_of(receiver)? else {
            return Err(LowerError::WithMutTarget(self.hir.expr(receiver).span));
        };
        let layout = self.list_layout(&list.ty, span)?;
        let capacity = layout.capacity(span)?;
        let idx = self.bind_index(index, span)?;
        let element = self.lower_elem_value(value, &layout)?;
        let len = self.descriptor_len(&list, span)?;
        let len = self.bind_temp(len, span);
        let guard = IndexGuard::Write { capacity };
        let bound = self.len_ref(len, span);
        self.guarded_index(idx, bound, guard, span)?;
        let addr = self.element_address(&list, idx, &layout, span)?;
        self.store_elem(addr, 0, element, &layout, span)?;
        self.grow_on_append(&list, (idx, len), span)?;
        Ok(self.unit_dummy(hid, span))
    }

    /// Store the list value `value` into the list at `place`, in place: its
    /// elements are written into the place's own buffer and its length
    /// replaces the place's (ruling R3 — the place keeps its reservation, and
    /// shares nothing with the value). A literal's elements are evaluated,
    /// every one, before the first store.
    pub(super) fn assign_list(
        &mut self,
        place: &Place,
        value: HirExprId,
    ) -> Result<(), LowerError> {
        let span = self.hir.expr(value).span;
        let layout = self.list_layout(&place.ty, span)?;
        let len = if matches!(self.hir.expr(value).kind, hir::ExprKind::List { .. }) {
            let values = self.lower_literal_elements(value, &layout)?;
            let buffer = self.descriptor_position(place, span)?;
            let buffer = self.bind_temp(buffer, span);
            let count = self.fill_elements(buffer, values, &layout, span)?;
            self.len_const(count, span)?
        } else {
            let source = self.list_source(value)?;
            let buffer = self.descriptor_position(place, span)?;
            let buffer = self.bind_temp(buffer, span);
            let len = self.copy_elements(&source, buffer, &layout, span)?;
            self.len_ref(len, span)
        };
        let offset = place.offset + self.len_word_offset(span)?;
        self.push_store(place.base, offset, len, span);
        Ok(())
    }

    /// The list `hid` looked at where it lies: a list place's descriptor
    /// words loaded without the copy a whole-value read takes, for the rep
    /// read `xs.value`, which re-views those words and keeps no buffer. Any
    /// other expression lowers as itself.
    pub(super) fn lower_view(&mut self, hid: HirExprId) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let is_list = self
            .types
            .types
            .get(&hid)
            .is_some_and(|ty| self.is_list_ty(ty));
        let place = if is_list { self.place_of(hid)? } else { None };
        let Some(place) = place else {
            return self.lower_expr(hid);
        };
        let row = self.descriptor_row(span)?;
        let addr = self.place_base(&place, span);
        let id = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: place.offset,
                repr: crate::layout::ValueRepr::Flat(row),
            },
            span,
        );
        self.record_type(id, hid);
        Ok(id)
    }

    /// The value a `with mut` yields: a never-read word typed as the mutation.
    pub(super) fn unit_dummy(&mut self, hid: HirExprId, span: Span) -> ExprId {
        let dummy = self.int_const(0, span);
        self.record_type(dummy, hid);
        dummy
    }
}
