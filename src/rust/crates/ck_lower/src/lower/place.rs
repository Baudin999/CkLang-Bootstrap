//! **Places** — the memory a writable value lives at, found by walking a
//! place path: a `let mut` frame, a record's frame, a field of a place, an
//! element of a list place.
//!
//! One walk serves every consumer, which is the point (Law 2): `with mut`
//! aims at a place (`xs[i]`, `g.xs[i]`, `xss[1][0]`, `c.xs` in actor state),
//! an index read through a place reads the elements where they lie, and a
//! whole value read out of a place is copied (ruling R3). A path that names
//! no memory — a call's result, an immutable binding, a literal — is not a
//! place, so nothing can write through it.
//!
//! A record local is a place because a record value IS a frame base, and
//! every record local's fields are stored in place (`record_seed`, the region
//! law: an actor handler's receiver is a record parameter). Its fields are
//! found by the layout the local was bound with; a record reached any other
//! way (a field, an element) by its type's declared row, the row it was
//! written under.

use std::sync::Arc;

use ck_hir::{self as hir, ExprId as HirExprId, LocalId};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{ExprId, ExprKind};
use crate::layout::RecordLayout;

use super::list_len::IndexGuard;
use super::{LowerError, Lowering};

/// A value of type `ty` stored at `offset` bytes from the address `base`
/// holds.
#[derive(Clone)]
pub(super) struct Place {
    pub(super) base: LocalId,
    pub(super) offset: u32,
    pub(super) ty: Ty,
}

impl Lowering<'_> {
    /// The place `hid` names, or `None` when it names no memory. Walking an
    /// element step reads that element, so it is guarded like a read: the
    /// element must exist before anything below it is reached.
    pub(super) fn place_of(&mut self, hid: HirExprId) -> Result<Option<Place>, LowerError> {
        let span = self.hir.expr(hid).span;
        match self.hir.expr(hid).kind {
            hir::ExprKind::Ref(hir::Resolution::Local(local)) => Ok(self.local_place(local)),
            hir::ExprKind::FieldAccess {
                receiver,
                field_name,
            } => {
                let Some(frame) = self.receiver_frame(receiver) else {
                    return Ok(None);
                };
                let Some(outer) = self.place_of(receiver)? else {
                    return Ok(None);
                };
                let slot = frame
                    .field(field_name)
                    .ok_or(LowerError::UnknownField(span))?;
                let ty = self.checked_ty(hid, span)?;
                Ok(Some(Place {
                    base: outer.base,
                    offset: outer.offset + slot.offset,
                    ty,
                }))
            }
            hir::ExprKind::Index { receiver, index } => {
                let Some(list) = self.place_of(receiver)? else {
                    return Ok(None);
                };
                let layout = self.list_layout(&list.ty, span)?;
                let idx = self.bind_index(index, span)?;
                let len = self.descriptor_len(&list, span)?;
                self.guarded_index(idx, len, IndexGuard::Read, span)?;
                let base = self.element_address(&list, idx, &layout, span)?;
                Ok(Some(Place {
                    base,
                    offset: 0,
                    ty: layout.elem,
                }))
            }
            _ => Ok(None),
        }
    }

    /// The place a local names: a `let mut` frame, or a record local's frame.
    fn local_place(&self, local: LocalId) -> Option<Place> {
        if !self.mut_frames.contains(&local) && !self.record_locals.contains_key(&local) {
            return None;
        }
        let ty = self.types.locals.get(&local)?.clone();
        Some(Place {
            base: local,
            offset: 0,
            ty,
        })
    }

    /// The field layout of the record `path` names: the one its local was
    /// bound with, when `path` is a record local; else its type's declared
    /// row, or a tuple's frame. Asked before the path is walked, so a path
    /// through something that has no fields emits nothing.
    fn receiver_frame(&self, path: HirExprId) -> Option<Arc<RecordLayout>> {
        if let hir::ExprKind::Ref(hir::Resolution::Local(local)) = self.hir.expr(path).kind
            && let Some(frame) = self.record_locals.get(&local)
        {
            return Some(Arc::clone(frame));
        }
        let ty = self.types.types.get(&path)?;
        self.record_layout_of_ty(ty)
            .or_else(|| self.value_frame_of(ty))
    }

    /// The type the checker recorded for `hid`.
    pub(super) fn checked_ty(&self, hid: HirExprId, span: Span) -> Result<Ty, LowerError> {
        self.types
            .types
            .get(&hid)
            .cloned()
            .ok_or(LowerError::ValueShape(span))
    }

    /// A fresh `Ref` to a place's base local.
    pub(super) fn place_base(&mut self, place: &Place, span: Span) -> ExprId {
        self.local_ref(place.base, span)
    }

    /// Read the value at `place` whole. A list, a record, a union or a tuple
    /// read out of memory is a copy of its own (rulings R3 and R15,
    /// `frame_copy`), so no later write to the memory shows through the value;
    /// anything else is its words, loaded.
    pub(super) fn read_place(
        &mut self,
        hid: HirExprId,
        place: &Place,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        if self.is_list_ty(&place.ty) {
            let layout = self.list_layout(&place.ty, span)?;
            let id = self.copy_list(place, &layout, span)?;
            self.record_type(id, hid);
            return Ok(id);
        }
        if let Some(frame) = self.frame_of_ty(&place.ty) {
            let copy = self.copied_frame(place, &frame, span)?;
            let id = self.local_ref(copy, span);
            self.record_type(id, hid);
            return Ok(id);
        }
        let repr = crate::layout::value_repr_of_ty(&self.builder, &place.ty)
            .ok_or(LowerError::ValueShape(span))?;
        let addr = self.place_base(place, span);
        let id = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: place.offset,
                repr,
            },
            span,
        );
        self.record_type(id, hid);
        Ok(id)
    }
}
