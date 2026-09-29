//! The list tier's **layout and construction**: what one list type looks like
//! in memory, the reservation it is built in, and the stores that fill it — a
//! literal's elements, one element.
//!
//! The list tier is one act per file: this one lays out and fills a buffer;
//! `list_copy` gives a list a buffer of its own; `list_slot` reads a
//! descriptor, names an element's address and reads or stores there;
//! `list_len` guards an index against the length and grows the length an
//! append moves. `place` finds the memory a writable list lives at.
//!
//! **The layout comes from the declared type, always** (`redesign_lists.md`
//! V1). A `List<T, N>` reserves `N × stride(T)` bytes (ruling R1, Law 4:
//! declared == actual) and its elements sit `stride(T)` apart, where the
//! stride is `T`'s representation read off the settled snapshots: a record
//! element lies in place under its declared row, anything else is its words.
//! No first element is consulted, so `[]` lays out exactly like `[1, 2]`
//! (cell `list_index_into_an_empty_literal`).
//!
//! **A buffer has one owner.** An immutable list is a span over memory
//! nobody writes, so a view shares it (`list_view_shares_the_buffer`). A
//! list stored into memory that can be written — a `let mut` binding, a
//! record field, a list element — owns a reservation of its own: a value
//! crossing into such a place is copied, and a whole value read back out of
//! one is copied again (ruling R3, `list_copy`).

use std::sync::Arc;

use ck_hir::{self as hir, ExprId as HirExprId, LocalId, Symbol};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{ConstVal, ExprId, ExprKind};
use crate::layout::{Crossing, RecordLayout, ValueRepr};

use super::place::Place;
use super::{LowerError, Lowering};

/// How one element of a list is read at its address.
#[derive(Clone)]
pub(super) enum ElemRead {
    /// The element's words, loaded at its representation — a scalar, a
    /// `String`, a nested list's descriptor, a tuple's words.
    Words(ValueRepr),
    /// A record element, laid out in place under its declared row. A record
    /// value is a frame base pointer, so the element's address IS its value
    /// (cell `record_as_list_element`).
    InPlace(Arc<RecordLayout>),
}

/// One list type's memory shape, read off the type and nothing else.
#[derive(Clone)]
pub(super) struct ListLayout {
    /// The list type itself — recorded on its reservation, which the
    /// footprint walk prices by it.
    pub(super) ty: Ty,
    /// The element type.
    pub(super) elem: Ty,
    /// How an element is read.
    pub(super) read: ElemRead,
    /// The bytes between two elements.
    pub(super) stride: u32,
    /// The declared bound `N`: the slots a reservation holds and the most the
    /// length may reach. `None` for a bound-free `List<T>`, which can be read
    /// but not reserved (Law 1).
    pub(super) size: Option<u32>,
}

impl ListLayout {
    /// The slots a reservation of this type holds — its bound. A bound-free
    /// type reserves nothing: the honest [`LowerError::ListLayout`].
    pub(super) fn capacity(&self, span: Span) -> Result<u32, LowerError> {
        self.size.ok_or(LowerError::ListLayout(span))
    }

    /// The bytes a reservation of this type holds: `size × stride`. A product
    /// the word cannot hold is refused, never truncated (Law 1).
    pub(super) fn bytes(&self, span: Span) -> Result<u32, LowerError> {
        self.capacity(span)?
            .checked_mul(self.stride)
            .ok_or(LowerError::ListLayout(span))
    }
}

/// A value evaluated and bound to a local, with the type it was checked at,
/// so a later reference to it reads as the value did — a record's frame is
/// then stored as its words, never as its base pointer.
#[derive(Clone)]
pub(super) struct Bound {
    local: LocalId,
    ty: Option<Ty>,
}

/// One element, evaluated and bound, waiting for its address: its words, a
/// record literal's per-field values keyed by the element row's offsets, or
/// the frame of a record, union or tuple value held elsewhere, to be copied
/// deep into the slot (`frame_copy`).
pub(super) enum ElemValue {
    Words(Bound),
    Fields(Vec<(u32, Bound)>),
    Frame(Place, Arc<RecordLayout>),
}

impl Lowering<'_> {
    /// The layout of a `List<T, N>` type. Anything that is not the `List`
    /// nominal, or whose element has no representation, is the honest
    /// [`LowerError::ListLayout`] at `span`.
    pub(super) fn list_layout(&self, ty: &Ty, span: Span) -> Result<ListLayout, LowerError> {
        let elem = self
            .list_element_ty(ty)
            .ok_or(LowerError::ListLayout(span))?;
        let read = match self.record_layout_of_ty(&elem) {
            Some(row) => ElemRead::InPlace(row),
            None => crate::layout::value_repr_of_ty(&self.builder, &elem)
                .map(ElemRead::Words)
                .ok_or(LowerError::ListLayout(span))?,
        };
        let stride = match &read {
            ElemRead::Words(repr) => repr.byte_width(),
            ElemRead::InPlace(row) => row.size,
        };
        Ok(ListLayout {
            ty: ty.clone(),
            elem,
            read,
            stride,
            size: list_bound(ty),
        })
    }

    /// The layout of the list type the checker recorded for `hid`.
    pub(super) fn list_layout_of(&self, hid: HirExprId) -> Result<ListLayout, LowerError> {
        let span = self.hir.expr(hid).span;
        let ty = self
            .types
            .types
            .get(&hid)
            .ok_or(LowerError::ListLayout(span))?;
        self.list_layout(ty, span)
    }

    /// Whether `ty` is the `List` nominal — read off the stdlib declaration's
    /// own id (`builder.list_id()`), never off a name.
    pub(super) fn is_list_ty(&self, ty: &Ty) -> bool {
        matches!(ty, Ty::Nominal { id, .. } if Some(*id) == self.builder.list_id())
    }

    /// The element type `T` of a `List<T, n>`: its first non-value argument.
    /// `None` for any type that is not the `List` nominal.
    pub(super) fn list_element_ty(&self, ty: &Ty) -> Option<Ty> {
        let Ty::Nominal { args, .. } = ty else {
            return None;
        };
        if !self.is_list_ty(ty) {
            return None;
        }
        args.iter()
            .find(|a| !matches!(a, Ty::Value { .. }))
            .cloned()
    }

    /// The `List` declaration's own `(position, len)` row — every `List<T, n>`
    /// shares it, whatever `T` and `n` are. No row means the stdlib declared
    /// none; that is an honest error, never a guessed pair.
    pub(super) fn descriptor_row(&self, span: Span) -> Result<Arc<RecordLayout>, LowerError> {
        self.builder
            .list_id()
            .and_then(|id| crate::layout::TypeShapes::record_layout(&self.builder, id))
            .filter(|row| {
                row.crossing == Crossing::Flat
                    && row.fields.len() == super::list_slot::DESCRIPTOR_WORDS
            })
            .ok_or(LowerError::ListLayout(span))
    }

    /// The bytes a `let mut` list's own frame holds (`mut_frame`): its
    /// descriptor, then its reservation — exactly what its type prices at.
    pub(super) fn list_frame_bytes(&self, ty: &Ty, span: Span) -> Result<u32, LowerError> {
        let layout = self.list_layout(ty, span)?;
        self.descriptor_row(span)?
            .size
            .checked_add(layout.bytes(span)?)
            .ok_or(LowerError::ListLayout(span))
    }

    /// Point the descriptor of the list frame at `place` at the reservation
    /// that follows it in the same frame ([`Self::list_frame_bytes`]).
    pub(super) fn seat_list_buffer(&mut self, place: &Place, span: Span) -> Result<(), LowerError> {
        let descriptor = self.descriptor_row(span)?.size;
        let base = self.place_base(place, span);
        let past = self.builder.alloc(
            ExprKind::Const(ConstVal::int_word(i64::from(descriptor))),
            span,
        );
        let buffer = self.builder.alloc(
            ExprKind::Offset {
                base,
                index: past,
                stride: 1,
            },
            span,
        );
        self.push_store(place.base, place.offset, buffer, span);
        Ok(())
    }

    /// A list value's two words composed into its descriptor.
    pub(super) fn list_value(
        &mut self,
        words: (ExprId, ExprId),
        ty: &Ty,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (position, len) = words;
        let layout = self.descriptor_row(span)?;
        let id = self.builder.alloc(
            ExprKind::FlatValue {
                layout,
                words: vec![position, len],
            },
            span,
        );
        self.builder.record_type(id, ty.clone());
        Ok(id)
    }

    /// The layout a list literal bound to `local` is built in: the slot's
    /// type, whose element type every element is carried into. A bound-free
    /// slot (`let xs: List<byte> = [1, 2]`) reserves what the literal's own
    /// type bounds, over the slot's element.
    pub(super) fn slot_list_layout(
        &self,
        local: LocalId,
        literal: HirExprId,
    ) -> Result<ListLayout, LowerError> {
        let Some(slot) = self
            .types
            .locals
            .get(&local)
            .filter(|ty| self.is_list_ty(ty))
        else {
            return self.list_layout_of(literal);
        };
        let span = self.hir.expr(literal).span;
        let mut layout = self.list_layout(slot, span)?;
        if layout.size.is_none() {
            let own = self.list_layout_of(literal)?;
            layout.size = own.size;
            layout.ty = with_bound_of(slot, &own.ty);
        }
        Ok(layout)
    }

    /// Lower a value headed for writable memory — a record field, a `with`
    /// override, an element: a list is an owned copy ([`Self::owned_list`]);
    /// a record or tuple that holds a list and was not just built is copied
    /// into a frame of its own, deep (`frame_copy`); anything else lowers as
    /// itself.
    pub(super) fn lower_stored(&mut self, hid: HirExprId) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let Some(ty) = self.types.types.get(&hid).cloned() else {
            return self.lower_expr(hid);
        };
        if self.is_list_ty(&ty) {
            let layout = self.list_layout(&ty, span)?;
            return self.owned_list(hid, &layout);
        }
        if self.owns_buffers(&ty) && !self.is_fresh_frame(hid) {
            let (source, frame) = self.frame_source(hid)?;
            let copy = self.copied_frame(&source, &frame, span)?;
            let id = self.local_ref(copy, span);
            self.builder.record_type(id, ty);
            return Ok(id);
        }
        self.lower_expr(hid)
    }

    /// A list literal in value position: a fresh reservation of its checked
    /// type, filled, and described (cell
    /// `an_expression_bodied_fn_returns_a_list_literal`).
    pub(super) fn lower_list_value(&mut self, hid: HirExprId) -> Result<ExprId, LowerError> {
        let layout = self.list_layout_of(hid)?;
        self.lower_list_literal(hid, &layout)
    }

    /// Build the literal `hid` into a fresh reservation of `layout` and
    /// describe it. `layout` is the type the literal lands in: its own
    /// checked type, or the `let` slot it coerces into, whose element type
    /// every element is carried into (`a_byte_list_literal_reads_back_its_element`).
    pub(super) fn lower_list_literal(
        &mut self,
        hid: HirExprId,
        layout: &ListLayout,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let values = self.lower_literal_elements(hid, layout)?;
        let buffer = self.reserve_list(layout, span)?;
        let count = self.fill_elements(buffer, values, layout, span)?;
        let position = self.local_ref(buffer, span);
        let len = self.len_const(count, span)?;
        self.list_value((position, len), &layout.ty, span)
    }

    /// Evaluate every element of the literal `hid`, in source order, each
    /// carried into `layout`'s element type and bound, before any is stored.
    pub(super) fn lower_literal_elements(
        &mut self,
        hid: HirExprId,
        layout: &ListLayout,
    ) -> Result<Vec<ElemValue>, LowerError> {
        let hir = self.hir;
        let hir::ExprKind::List { elements } = &hir.expr(hid).kind else {
            return Err(LowerError::ListLayout(hir.expr(hid).span));
        };
        elements
            .iter()
            .map(|&element| self.lower_elem_value(element, layout))
            .collect()
    }

    /// Store evaluated elements at slots `0..` of the buffer `buffer` and
    /// answer how many there were — the literal's length.
    pub(super) fn fill_elements(
        &mut self,
        buffer: LocalId,
        values: Vec<ElemValue>,
        layout: &ListLayout,
        span: Span,
    ) -> Result<u32, LowerError> {
        let count = u32::try_from(values.len()).map_err(|_| LowerError::ListLayout(span))?;
        if count > layout.capacity(span)? {
            return Err(LowerError::ListLayout(span));
        }
        for (slot, value) in (0..count).zip(values) {
            let offset = slot * layout.stride;
            self.store_elem(buffer, offset, value, layout, span)?;
        }
        Ok(count)
    }

    /// Evaluate one element headed for a slot of `layout` and bind it. A
    /// headed record literal into a record element keeps its per-field
    /// values, each keyed by the offset the element's declared ROW gives its
    /// name — the row every reader of the element assumes, whatever order the
    /// source spelled the fields in (`record_list_element_field_order_follows_the_declaration`).
    /// A list-typed element is an owned copy ([`Self::owned_list`]); another
    /// record, union or tuple value is copied frame for frame at the store; any
    /// other element is its words, carried into the element type.
    pub(super) fn lower_elem_value(
        &mut self,
        element: HirExprId,
        layout: &ListLayout,
    ) -> Result<ElemValue, LowerError> {
        self.reject_payload_value(element)?;
        let span = self.hir.expr(element).span;
        let hir = self.hir;
        if let (
            ElemRead::InPlace(row),
            hir::ExprKind::Record {
                ty: Some(_),
                fields,
            },
        ) = (&layout.read, &hir.expr(element).kind)
        {
            let mut bound = Vec::with_capacity(fields.len());
            for field in fields {
                let offset = row
                    .field(field.name)
                    .ok_or(LowerError::UnknownField(field.name_span))?
                    .offset;
                let value = self.lower_stored(field.value)?;
                bound.push((offset, self.bind_typed(value, span)));
            }
            return Ok(ElemValue::Fields(bound));
        }
        if self.frame_of_ty(&layout.elem).is_some() {
            let (source, frame) = self.frame_source(element)?;
            return Ok(ElemValue::Frame(source, frame));
        }
        let value = if self.is_list_ty(&layout.elem) {
            let inner = self.list_layout(&layout.elem, span)?;
            self.owned_list(element, &inner)?
        } else {
            let value = self.lower_expr(element)?;
            let from = self
                .types
                .types
                .get(&element)
                .and_then(|t| self.leaf_repr_of_ty(t));
            self.coerce(value, from, Some(layout.elem.clone()), span)?
        };
        Ok(ElemValue::Words(self.bind_typed(value, span)))
    }

    /// Store one evaluated element of `layout` at `offset` from the address
    /// `addr`.
    pub(super) fn store_elem(
        &mut self,
        addr: LocalId,
        offset: u32,
        value: ElemValue,
        layout: &ListLayout,
        span: Span,
    ) -> Result<(), LowerError> {
        match value {
            ElemValue::Words(bound) => {
                let value = self.bound_ref(&bound, span);
                self.push_store(addr, offset, value, span);
            }
            ElemValue::Fields(fields) => {
                for (field_offset, bound) in fields {
                    let value = self.bound_ref(&bound, span);
                    self.push_store(addr, offset + field_offset, value, span);
                }
            }
            ElemValue::Frame(source, frame) => {
                let slot = Place {
                    base: addr,
                    offset,
                    ty: layout.elem.clone(),
                };
                let dst = self
                    .frame_of_ty(&layout.elem)
                    .ok_or(LowerError::ListLayout(span))?;
                self.copy_frame((&source, &frame), (&slot, &dst), span)?;
            }
        }
        Ok(())
    }

    /// Bind `value` to a fresh local, keeping its type.
    fn bind_typed(&mut self, value: ExprId, span: Span) -> Bound {
        let ty = self.builder.type_of(value).cloned();
        Bound {
            local: self.bind_temp(value, span),
            ty,
        }
    }

    /// A fresh reference to a bound value, typed as the value was.
    fn bound_ref(&mut self, bound: &Bound, span: Span) -> ExprId {
        let id = self.local_ref(bound.local, span);
        if let Some(ty) = &bound.ty {
            self.builder.record_type(id, ty.clone());
        }
        id
    }

    /// A fresh arena reservation of `layout`: `size × stride` bytes, stamped
    /// with the list type so the footprint walk prices exactly what was
    /// reserved (ruling R1).
    pub(super) fn reserve_list(
        &mut self,
        layout: &ListLayout,
        span: Span,
    ) -> Result<LocalId, LowerError> {
        let bytes = layout.bytes(span)?;
        let size = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(i64::from(bytes))), span);
        self.arena_alloc_local(&layout.ty, size, span)
    }

    /// Bind a list VALUE's words into a frame of the descriptor's shape and
    /// answer the place they sit at — how a list that lives in no memory yet
    /// (a call's result, an immutable binding, a literal) has its two words
    /// read, the same flat→frame bridge the rep read `v.value` takes.
    pub(super) fn spill_list(&mut self, value: ExprId, span: Span) -> Result<Place, LowerError> {
        let row = self.descriptor_row(span)?;
        let ty = self
            .builder
            .type_of(value)
            .cloned()
            .ok_or(LowerError::ListLayout(span))?;
        let frame_ty = self.descriptor_ty(&row);
        let base = self.bind_frame(row.size, &frame_ty, span);
        self.push_store(base, 0, value, span);
        Ok(Place {
            base,
            offset: 0,
            ty,
        })
    }

    /// The descriptor row as a type — `(| position: usize, len: usize |)` —
    /// recorded on a frame that holds nothing but a list's two words, so the
    /// footprint walk prices it at exactly those words.
    fn descriptor_ty(&self, row: &RecordLayout) -> Ty {
        let word = self.builder.word_ty();
        let slots: Vec<(Symbol, Ty)> = row.fields.iter().map(|s| (s.name, word.clone())).collect();
        Ty::NamedTuple(slots)
    }
}

/// The written bound `N` of a `List<T, N>`: its integer value argument.
fn list_bound(ty: &Ty) -> Option<u32> {
    let Ty::Nominal { args, .. } = ty else {
        return None;
    };
    args.iter().find_map(|a| match a {
        Ty::Value {
            value: ck_types::ConstValue::Int(n),
            ..
        } => u32::try_from(*n).ok(),
        _ => None,
    })
}

/// `slot` with the bound `bounded` carries: a bound-free list type given the
/// size its value was reserved at.
fn with_bound_of(slot: &Ty, bounded: &Ty) -> Ty {
    let (Ty::Nominal { id, args }, Ty::Nominal { args: theirs, .. }) = (slot, bounded) else {
        return slot.clone();
    };
    let mut args = args.clone();
    args.extend(
        theirs
            .iter()
            .filter(|a| matches!(a, Ty::Value { .. }))
            .cloned(),
    );
    Ty::Nominal { id: *id, args }
}
