//! The **`let mut` frame store** and the one write a place takes
//! (`redesign_lists.md` V1: every `let mut` value that is not a register word
//! is one frame store — lists, records, unions, tuples, `String`s, `Bool`s
//! alike). A generic union, `Option<T>`, has no frame until layouts are keyed
//! by instantiation (V2), and its binder is refused with `PayloadLayout`.
//!
//! A `let mut` binder of such a value reserves a frame of its type's size and
//! binds the local to the frame's base; the local is then a place (`place`)
//! and nothing else about it is special. A list's frame holds its descriptor
//! and, right after it, the `size × stride` bytes it reserves (ruling R1), so
//! the frame is exactly what its type prices at. Reads and writes go through
//! the place: a read copies what could alias (ruling R3), a write stores into
//! the memory the binder owns. Because the value never moves out of that
//! memory, nothing about it threads through a loop head or a match merge —
//! only a register `Int` does (`mut_lower`).

use std::sync::Arc;

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{LetBinding, StmtKind};
use crate::layout::{Crossing, RecordLayout, ValueRepr, value_repr_of_ty};

use super::place::Place;
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Bind `let mut user: ty = value` into a frame of its own: reserve it,
    /// bind `user` to its base, and store the initializer there exactly as a
    /// later `user with mut value` would.
    pub(super) fn lower_let_mut_frame(
        &mut self,
        user: LocalId,
        value: HirExprId,
        ty: &Ty,
        span: Span,
    ) -> Result<(), LowerError> {
        let size = self.frame_size(ty, span)?;
        let base = self.bind_frame(size, ty, span);
        let base_ref = self.local_ref(base, span);
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::Simple(Some(user)),
                value: base_ref,
            },
            span,
        );
        self.local_words.insert(user, 1);
        self.mut_frames.insert(user);
        let place = Place {
            base: user,
            offset: 0,
            ty: ty.clone(),
        };
        if self.is_list_ty(ty) {
            self.seat_list_buffer(&place, span)?;
        }
        self.assign_place(&place, value)
    }

    /// The bytes a `let mut` frame of `ty` holds. A list's is its descriptor
    /// followed by its reservation, a union's or tuple's is its frame,
    /// anything else is its representation's width.
    fn frame_size(&self, ty: &Ty, span: Span) -> Result<u32, LowerError> {
        // A mixed union whose frame the driver could not plan (a generic
        // parent, `Option<T>`, before layouts are keyed by instantiation) has
        // no size to reserve: the honest error its construction also takes.
        if self.is_mixed_union_ty(ty) && self.value_frame_of(ty).is_none() {
            return Err(LowerError::PayloadLayout(span));
        }
        if self.is_list_ty(ty) {
            return self.list_frame_bytes(ty, span);
        }
        // A union's value is one word, the address of its frame; the frame the
        // binder owns is the whole frame, tag and widest payload.
        if let Some(frame) = self.value_frame_of(ty) {
            return Ok(frame.size);
        }
        value_repr_of_ty(&self.builder, ty)
            .map(|repr| repr.byte_width())
            .ok_or(LowerError::MutLocalShape(span))
    }

    /// Store `value` at `place`, the write every place path takes: a list
    /// into the place's own buffer (`list_slot`); a record, union or tuple
    /// frame by a deep copy of the value's frame (`frame_copy`), or field by
    /// field for a headless brace; anything else its words, carried into the
    /// place's type.
    pub(super) fn assign_place(
        &mut self,
        place: &Place,
        value: HirExprId,
    ) -> Result<(), LowerError> {
        let span = self.hir.expr(value).span;
        if self.is_list_ty(&place.ty) {
            return self.assign_list(place, value);
        }
        if let Some(frame) = self.frame_at(place) {
            let hir = self.hir;
            if let Some(fields) = super::record_shape::headless_brace(hir, value) {
                return self.store_brace_at(place, &frame, fields);
            }
            let (source, source_frame) = self.frame_source(value)?;
            return self.copy_frame((&source, &source_frame), (place, &frame), span);
        }
        self.reject_payload_value(value)?;
        let raw = self.lower_expr(value)?;
        let from = self
            .builder
            .type_of(raw)
            .and_then(|t| self.leaf_repr_of_ty(t));
        let stored = self.coerce(raw, from, Some(place.ty.clone()), span)?;
        self.push_store(place.base, place.offset, stored, span);
        Ok(())
    }

    /// The frame the value at `place` is laid out in: a record local's own
    /// plan at its root, else its type's frame.
    fn frame_at(&self, place: &Place) -> Option<Arc<RecordLayout>> {
        let frame = self.frame_of_ty(&place.ty)?;
        let whole_local =
            place.offset == 0 && self.types.locals.get(&place.base) == Some(&place.ty);
        match self.record_locals.get(&place.base) {
            Some(own) if whole_local => Some(Arc::clone(own)),
            _ => Some(frame),
        }
    }

    /// Store each field of a headless brace at its slot in the frame at
    /// `place`, each through [`Self::assign_place`], so a list field is
    /// copied into the field's own buffer like any other write to it.
    fn store_brace_at(
        &mut self,
        place: &Place,
        frame: &RecordLayout,
        fields: &[hir::FieldInit],
    ) -> Result<(), LowerError> {
        for field in fields {
            let slot = frame
                .field(field.name)
                .ok_or(LowerError::UnknownField(field.name_span))?;
            let span = self.hir.expr(field.value).span;
            let ty = match &slot.ty {
                Some(ty) => ty.clone(),
                None => self.checked_ty(field.value, span)?,
            };
            let at = Place {
                base: place.base,
                offset: place.offset + slot.offset,
                ty,
            };
            self.assign_place(&at, field.value)?;
        }
        Ok(())
    }

    /// The frame layout of a value that IS a frame base but crosses by value —
    /// a `data` union's tagged record (the one row every member shares), an
    /// `or`-union's tagged frame, a tuple. Reading one whole out of a place
    /// copies it, since its value is an address into the place.
    pub(super) fn value_frame_of(&self, ty: &Ty) -> Option<Arc<RecordLayout>> {
        let frame = match ty {
            Ty::Union(members) => self
                .union_frame_of_ty(ty)
                .or_else(|| self.shared_member_row(members)),
            Ty::Nominal { .. } => self.record_layout_of_ty(ty),
            _ => match value_repr_of_ty(&self.builder, ty)? {
                ValueRepr::Record(frame) => Some(frame),
                _ => None,
            },
        }?;
        (frame.crossing == Crossing::ByValue).then_some(frame)
    }

    /// The one frame row every member of a `data` union points at — the
    /// driver clones one row into every variant's key, so sharing it is
    /// pointer identity, not two layouts that happen to agree.
    fn shared_member_row(&self, members: &[Ty]) -> Option<Arc<RecordLayout>> {
        let mut rows = members.iter().map(|m| self.record_layout_of_ty(m));
        let first = rows.next()??;
        rows.all(|row| row.is_some_and(|r| Arc::ptr_eq(&r, &first)))
            .then_some(first)
    }
}
