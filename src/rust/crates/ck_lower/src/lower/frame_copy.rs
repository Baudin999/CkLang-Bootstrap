//! The **one value copy**: every whole value that moves between two pieces of
//! memory, a record, a union, a tuple, a list, an element, moves here, and the
//! copy is deep (ruling R15, `redesign_lists.md`).
//!
//! A frame is copied slot by slot. A slot whose type owns a buffer (a list, or
//! a record or tuple holding one) is copied by value, so the destination gets
//! a buffer of its own (`list_copy`); every other slot moves as its words. Two
//! frames of one layout pair their slots by position; two layouts of one
//! record type (a literal's plan and the declared row) pair them by name.

use std::sync::Arc;

use ck_hir::{self as hir, ExprId as HirExprId};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::ExprKind;
use crate::layout::{RecordLayout, ValueRepr, value_repr_of_ty};

use super::place::Place;
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// The frame a value of `ty` is laid out in, when its value is the
    /// address of one: a record's declared row, a `data` union's shared row,
    /// an `or`-union's tagged frame, a tuple's frame.
    pub(super) fn frame_of_ty(&self, ty: &Ty) -> Option<Arc<RecordLayout>> {
        match ty {
            Ty::Union(_) => self.value_frame_of(ty),
            _ => self
                .record_layout_of_ty(ty)
                .or_else(|| self.value_frame_of(ty)),
        }
    }

    /// Whether a value of `ty` holds a list buffer anywhere in its words, so
    /// copying its words alone would share that buffer.
    pub(super) fn owns_buffers(&self, ty: &Ty) -> bool {
        if self.is_list_ty(ty) {
            return true;
        }
        self.frame_of_ty(ty)
            .is_some_and(|frame| self.frame_owns_buffers(&frame))
    }

    fn frame_owns_buffers(&self, frame: &RecordLayout) -> bool {
        frame
            .fields
            .iter()
            .any(|slot| match (&slot.ty, &slot.repr) {
                (Some(ty), _) => self.owns_buffers(ty),
                (None, ValueRepr::Record(row)) => self.frame_owns_buffers(row),
                (None, _) => false,
            })
    }

    /// Copy the value of type `dst.ty` at `src` over `dst`, deep.
    pub(super) fn copy_value(
        &mut self,
        src: &Place,
        dst: &Place,
        span: Span,
    ) -> Result<(), LowerError> {
        if self.is_list_ty(&dst.ty) {
            let layout = self.list_layout(&dst.ty, span)?;
            let list = self.copy_list(src, &layout, span)?;
            self.push_store(dst.base, dst.offset, list, span);
            return Ok(());
        }
        if let Some(frame) = self.frame_of_ty(&dst.ty) {
            return self.copy_frame((src, &frame), (dst, &frame), span);
        }
        let repr = value_repr_of_ty(&self.builder, &dst.ty).ok_or(LowerError::ValueShape(span))?;
        self.copy_words(src, dst, repr, span);
        Ok(())
    }

    /// Copy the frame laid out as `src.1` at `src.0` over the one laid out as
    /// `dst.1` at `dst.0`, slot by slot, deep. Both describe one type. Slots
    /// pair by name when every name is one field of each frame (a literal's
    /// plan against the declared row), else by position (a tuple, a union's
    /// words); a slot the source does not carry is a frame-integrity failure,
    /// never a partial copy (Law 4).
    pub(super) fn copy_frame(
        &mut self,
        src: (&Place, &RecordLayout),
        dst: (&Place, &RecordLayout),
        span: Span,
    ) -> Result<(), LowerError> {
        let ((from, from_frame), (to, to_frame)) = (src, dst);
        let by_name = to_frame.fields.iter().all(|slot| {
            from_frame
                .fields
                .iter()
                .filter(|s| s.name == slot.name)
                .count()
                == 1
        });
        for (k, slot) in to_frame.fields.iter().enumerate() {
            let source = if by_name {
                from_frame.field(slot.name)
            } else {
                from_frame.fields.get(k).filter(|s| s.offset == slot.offset)
            };
            let source = source
                .filter(|s| s.repr.word_count() == slot.repr.word_count())
                .ok_or(LowerError::RecordLayout(span))?;
            let at = |place: &Place, offset: u32, ty: Ty| Place {
                base: place.base,
                offset: place.offset + offset,
                ty,
            };
            match (&slot.ty, &slot.repr) {
                (Some(ty), _) if self.owns_buffers(ty) => {
                    let (a, b) = (
                        at(from, source.offset, ty.clone()),
                        at(to, slot.offset, ty.clone()),
                    );
                    self.copy_value(&a, &b, span)?;
                }
                (_, ValueRepr::Record(row)) => {
                    let row = Arc::clone(row);
                    let (a, b) = (
                        at(from, source.offset, Ty::Unknown),
                        at(to, slot.offset, Ty::Unknown),
                    );
                    self.copy_frame((&a, &row), (&b, &row), span)?;
                }
                (_, repr) => {
                    let (a, b) = (
                        at(from, source.offset, Ty::Unknown),
                        at(to, slot.offset, Ty::Unknown),
                    );
                    self.copy_words(&a, &b, repr.clone(), span);
                }
            }
        }
        Ok(())
    }

    /// Move one value's words, `repr` wide, from `src` to `dst`.
    fn copy_words(&mut self, src: &Place, dst: &Place, repr: ValueRepr, span: Span) {
        let addr = self.place_base(src, span);
        let load = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: src.offset,
                repr,
            },
            span,
        );
        self.push_store(dst.base, dst.offset, load, span);
    }

    /// Where the frame of the record-like value `hid` sits and how it is laid
    /// out, to be copied from: a record local's own frame and plan; any other
    /// place where it lies, under its type's frame; any other value
    /// materialized and bound first.
    pub(super) fn frame_source(
        &mut self,
        hid: HirExprId,
    ) -> Result<(Place, Arc<RecordLayout>), LowerError> {
        let span = self.hir.expr(hid).span;
        let ty = self.checked_ty(hid, span)?;
        if let hir::ExprKind::Ref(hir::Resolution::Local(local)) = self.hir.expr(hid).kind
            && let Some(frame) = self.record_locals.get(&local)
        {
            let frame = Arc::clone(frame);
            return Ok((
                Place {
                    base: local,
                    offset: 0,
                    ty,
                },
                frame,
            ));
        }
        let frame = self.frame_of_ty(&ty).ok_or(LowerError::ValueShape(span))?;
        if let Some(place) = self.place_of(hid)? {
            return Ok((place, frame));
        }
        let value = self.lower_expr(hid)?;
        let base = self.bind_temp(value, span);
        Ok((
            Place {
                base,
                offset: 0,
                ty,
            },
            frame,
        ))
    }

    /// A copy of the whole frame value at `place`, in a frame of its own: the
    /// value a whole read out of memory yields (ruling R3).
    pub(super) fn copied_frame(
        &mut self,
        place: &Place,
        frame: &Arc<RecordLayout>,
        span: Span,
    ) -> Result<hir::LocalId, LowerError> {
        let copy = Place {
            base: self.bind_frame(frame.size, &place.ty, span),
            offset: 0,
            ty: place.ty.clone(),
        };
        self.copy_frame((place, frame), (&copy, frame), span)?;
        Ok(copy.base)
    }

    /// Whether the value `hid` is a frame just built for it, which a binding
    /// may take over without a copy: a record literal or a `with` update,
    /// whose lists were copied in as it was built; or a call's by-value
    /// result that holds no list, since a result's words may still name a
    /// buffer some other binding holds. Anything else names memory someone
    /// else holds.
    pub(super) fn is_fresh_frame(&self, hid: HirExprId) -> bool {
        match self.hir.expr(hid).kind {
            hir::ExprKind::Record { .. } | hir::ExprKind::With { .. } => true,
            hir::ExprKind::Call { .. } => !self
                .types
                .types
                .get(&hid)
                .is_some_and(|ty| self.owns_buffers(ty)),
            _ => false,
        }
    }

    /// Whether a value of `ty` is a list or a frame, the values a whole read
    /// out of memory copies.
    pub(super) fn owns_frame_or_list(&self, ty: &Ty) -> bool {
        self.is_list_ty(ty) || self.frame_of_ty(ty).is_some()
    }

    /// Whether `hid` names a record binding that can be written after this
    /// read: a `let mut` local or the actor receiver (`types.mut_locals`).
    pub(super) fn is_writable_record(&self, hid: HirExprId) -> bool {
        matches!(
            self.hir.expr(hid).kind,
            hir::ExprKind::Ref(hir::Resolution::Local(local))
                if self.types.mut_locals.contains(&local) && self.record_locals.contains_key(&local)
        )
    }

    /// The frame a `let` of the record-like `value` binds: its own when it was
    /// just built or names an immutable binding; a copy when it names a
    /// binding that can still be written, or a call's result whose lists may be
    /// some binding's buffers — a later write there would otherwise show
    /// through the new binding (Law 4).
    pub(super) fn bound_frame(
        &mut self,
        value: HirExprId,
        span: Span,
    ) -> Result<(hir::LocalId, Arc<RecordLayout>), LowerError> {
        let copy = match self.hir.expr(value).kind {
            hir::ExprKind::Ref(hir::Resolution::Local(_)) => self.is_writable_record(value),
            _ => !self.is_fresh_frame(value),
        };
        if !copy {
            return self.lower_record_like(value);
        }
        let (source, frame) = self.frame_source(value)?;
        Ok((self.copied_frame(&source, &frame, span)?, frame))
    }
}
