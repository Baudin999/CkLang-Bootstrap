//! The record tier's desugaring (LC3) — construction, projection, destructure,
//! and `with`-update through the memory primitives (replacing the codegen
//! modules that hand-emitted them: `ck_codegen/src/record.rs`, `binding.rs`).
//!
//! Everything here rides on the [`crate::layout`] frame law: the pass lowers a
//! record's field values first, plans the layout from their **value shapes**
//! (enriched by the LC1 type side-table where a shape alone cannot decide),
//! and then emits primitives whose offsets/widths are already settled — the
//! backend re-derives nothing:
//!
//! - **construction** `R { f: e, … }` — a [`ExprKind::FrameAlloc`] + one
//!   [`ExprKind::Store`] per field at its planned offset;
//! - **projection** `r.f` — a [`ExprKind::Load`] at `f`'s offset off `r`'s base;
//! - **destructure** `let R { x, y } = r` — one `Load`-initialized simple
//!   `let` per pun binder;
//! - **`with`-update** `r with { f: e }` — a fresh `FrameAlloc`, a word-for-word
//!   copy of the source frame, then a `Store` per overridden field
//!   (copy-override, no new primitive; the source record is untouched).
//!
//! **Record-like positions** are deterministic HIR shapes: a headed record
//! literal, a `with`-override whose value is the headless brace, and a
//! reference to a record-bound local (`record_locals`). A record list
//! element is written by the list tier under its declared row (`list_lower`);
//! a `FieldAccess` off anything that is no record stays a `FieldAccess` node
//! (a type attribute read, `u64.size`, which the driver folds). What is
//! record-like but cannot be planned is an honest [`LowerError`], never a
//! guess.

use std::sync::Arc;

use ck_hir::{self as hir, ExprId as HirExprId, LocalId, Symbol};
use ck_span::Span;

use crate::floor_ir::{ExprId, ExprKind, LetBinding, StmtKind};
use crate::layout::{self, FieldSlot, RecordLayout, ValueRepr};

use super::record_shape::{headless_brace, rest_binding};
use super::{LowerError, Lowering};

impl Lowering<'_> {
    /// Whether `hid` lowers as a **frame record value** — the LC3 record-like
    /// frame: a headed record literal, a `with`-override (headless brace on
    /// the right, record-like base on the left), or a record-bound local.
    pub(super) fn hir_record_like(&self, hid: HirExprId) -> bool {
        match &self.hir.expr(hid).kind {
            hir::ExprKind::Record { ty: Some(_), .. } => true,
            hir::ExprKind::With { base, value } => {
                headless_brace(self.hir, *value).is_some() && self.hir_record_like(*base)
            }
            hir::ExprKind::Ref(hir::Resolution::Local(local)) => {
                self.record_locals.contains_key(local)
            }
            // The generic record-typed VALUE expression (the trailing
            // `lower_record_like` arm): any expression whose CHECKED type
            // carries a shared ABI row — a record-returning call, a
            // record-typed field projection (`p.Address with { … }`) —
            // materializes as a frame base and is record-like. Shape-selected
            // on the type's layout row, never a name.
            _ => self
                .types
                .types
                .get(&hid)
                .and_then(|ty| self.record_layout_of_ty(ty))
                .is_some(),
        }
    }

    /// Lower a record-like expression (see [`Self::hir_record_like`]) to the
    /// local holding its frame base pointer plus its planned layout. A
    /// record-bound local is returned as-is (no copy); a literal / `with`
    /// materializes its frame into the current block.
    pub(super) fn lower_record_like(
        &mut self,
        hid: HirExprId,
    ) -> Result<(LocalId, Arc<RecordLayout>), LowerError> {
        let hir = self.hir;
        match &hir.expr(hid).kind {
            hir::ExprKind::Record { fields, .. } => self.lower_record_ctor(hid, fields),
            hir::ExprKind::With { base, value } => self.lower_with_update(hid, *base, *value),
            hir::ExprKind::Ref(hir::Resolution::Local(local)) => {
                let layout = Arc::clone(&self.record_locals[local]);
                Ok((*local, layout))
            }
            // The generic record-typed VALUE expression — a record-returning
            // call, a record-typed field projection as a `with` base — binds
            // its base word to a fresh local under the shared ABI row
            // ([`Self::lower_record_value_expr`], `record_seed`).
            _ => self.lower_record_value_expr(hid),
        }
    }

    /// Desugar a record construction: lower the field values in source order,
    /// plan the frame layout from their shapes, bind a fresh base local to a
    /// [`ExprKind::FrameAlloc`] (typed with the record's checked type — the
    /// arena-footprint walk reads it), and store each field at its offset.
    fn lower_record_ctor(
        &mut self,
        hid: HirExprId,
        fields: &[hir::FieldInit],
    ) -> Result<(LocalId, Arc<RecordLayout>), LowerError> {
        let span = self.hir.expr(hid).span;
        let mut lowered = Vec::with_capacity(fields.len());
        for field in fields {
            // A mixed-union field value would alias its frame pointer into
            // the record — the LC5 ABI scope-out, an honest error.
            self.reject_payload_value(field.value)?;
            let value_span = self.hir.expr(field.value).span;
            lowered.push((field.name, self.lower_stored(field.value)?, value_span));
        }
        let layout = self.plan_lowered_fields(&lowered)?;
        let base = self.ctor_base(hid, span, layout.size);
        for (slot, (_, value, value_span)) in layout.fields.iter().zip(&lowered) {
            self.push_store(base, slot.offset, *value, *value_span);
        }
        let layout = Arc::new(layout);
        self.record_locals.insert(base, Arc::clone(&layout));
        Ok((base, layout))
    }

    /// Desugar the `with`-update override `base with { f: e, … }`: materialize
    /// the base frame, allocate a fresh frame of the same layout, copy every
    /// field word-for-word (`Load` + `Store` at the field's offset), then
    /// evaluate and store each overridden field — the base record is never
    /// mutated (`with` is copy-override, the sole mutation surface).
    fn lower_with_update(
        &mut self,
        hid: HirExprId,
        base: HirExprId,
        value: HirExprId,
    ) -> Result<(LocalId, Arc<RecordLayout>), LowerError> {
        let span = self.hir.expr(hid).span;
        let (src, layout) = self.lower_record_like(base)?;
        let dst = self.bind_frame_base(hid, layout.size, span);
        // The base is copied deep (R15): a list field of the new record owns
        // a buffer of its own, so writing it leaves the base alone.
        let ty = self.checked_ty(hid, span)?;
        let at = |base| super::place::Place {
            base,
            offset: 0,
            ty: ty.clone(),
        };
        self.copy_frame((&at(src), &layout), (&at(dst), &layout), span)?;
        let overrides = headless_brace(self.hir, value).unwrap_or_default();
        for field in overrides {
            self.lower_override(dst, &layout, field)?;
        }
        self.record_locals.insert(dst, Arc::clone(&layout));
        Ok((dst, layout))
    }

    /// Lower one `with`-override field: evaluate its value, find its slot in
    /// the base layout, require the value's word shape to match the slot's
    /// (frame integrity — a mismatch is an honest error, though TY6 already
    /// rejected it on the checked paths), and store it over the copied word(s).
    fn lower_override(
        &mut self,
        dst: LocalId,
        layout: &RecordLayout,
        field: &hir::FieldInit,
    ) -> Result<(), LowerError> {
        // A mixed-union override value would alias its frame pointer into the
        // copied record — the LC5 ABI scope-out, an honest error.
        self.reject_payload_value(field.value)?;
        let value_span = self.hir.expr(field.value).span;
        let value = self.lower_stored(field.value)?;
        let Some(slot) = layout.field(field.name).cloned() else {
            return Err(LowerError::UnknownField(field.name_span));
        };
        let repr = self
            .floor_repr(value)
            .ok_or(LowerError::RecordLayout(value_span))?;
        if repr.word_count() != slot.repr.word_count() {
            return Err(LowerError::RecordLayout(value_span));
        }
        self.push_store(dst, slot.offset, value, value_span);
        Ok(())
    }

    /// Lower a `receiver.field` projection: off a record-like receiver it
    /// desugars to a [`ExprKind::Load`] ([`Self::lower_record_field`]); the
    /// only other receiver is a driver-folded type attribute read
    /// (`u64.size`), which keeps the `FieldAccess` node.
    ///
    /// An indexed list element `xs[i].field` needs no arm of its own: a record
    /// element's read IS its strided address (`list_lower`), so the receiver is
    /// an ordinary record-typed value expression and the record-like arm plans
    /// it off the element's own declared row. It had a dedicated arm while the
    /// index-read could not produce a record value; now that it can, a second
    /// path to the same bytes is a second layout waiting to disagree.
    pub(super) fn lower_field_access(
        &mut self,
        hid: HirExprId,
        receiver: HirExprId,
        field_name: Symbol,
    ) -> Result<ExprId, LowerError> {
        // A value parameter's read (`xs.size`) is a number in the type.
        if let Some(read) = self.types.bound_reads.get(&hid).copied() {
            return Ok(self.lower_bound_read(hid, read));
        }
        // A folded field of a const record is its immediate (`measured.myfile`).
        if let hir::ExprKind::Ref(hir::Resolution::Item(hir::ItemRef::Const(cid))) =
            self.hir.expr(receiver).kind
            && let Some(val) = self.const_facts.get_field(cid, field_name).cloned()
        {
            return Ok(self.lower_const_val(hid, &val, self.hir.expr(hid).span));
        }
        // A list, record, union or tuple read whole out of a field of memory
        // is a copy of its own (rulings R3 and R15), so a later write to the
        // field does not show through the value read here.
        if self
            .types
            .types
            .get(&hid)
            .is_some_and(|ty| self.owns_frame_or_list(ty))
            && let Some(place) = self.place_of(hid)?
        {
            return self.read_place(hid, &place);
        }
        if self.hir_record_like(receiver) {
            return self.lower_record_field(hid, receiver, field_name);
        }
        // The reserved rep read `v.value` — a newtype's flat value re-viewed as
        // its representation, recognized structurally (`super::newtype_lower`).
        if self.is_rep_read(hid, receiver) {
            return self.lower_rep_read(hid, receiver);
        }
        let span = self.hir.expr(hid).span;
        let kind = ExprKind::FieldAccess {
            receiver: self.lower_expr(receiver)?,
            field_name,
        };
        let id = self.builder.alloc(kind, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Lower a `with` expression in value position: the override form (a
    /// record-like base + the headless brace) desugars to the frame copy
    /// ([`Self::lower_with_update`]) and yields a reference to the new frame's
    /// base local; the projection forms stay a spanned `Unsupported` node
    /// (codegen rejects them honestly — exactly the pre-LC3 behavior).
    pub(super) fn lower_with_value(&mut self, hid: HirExprId) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        if !self.hir_record_like(hid) {
            let id = self.builder.alloc(ExprKind::Unsupported, span);
            self.record_type(id, hid);
            return Ok(id);
        }
        let (base, _layout) = self.lower_record_like(hid)?;
        let id = self
            .builder
            .alloc(ExprKind::Ref(hir::Resolution::Local(base)), span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Desugar a projection `receiver.field` off a record-like receiver to a
    /// [`ExprKind::Load`] at the field's planned offset, typed with the
    /// projection's checked type.
    pub(super) fn lower_record_field(
        &mut self,
        hid: HirExprId,
        receiver: HirExprId,
        field_name: Symbol,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let (base, layout) = self.lower_record_like(receiver)?;
        let slot = layout
            .field(field_name)
            .cloned()
            .ok_or(LowerError::UnknownField(span))?;
        let addr = self.local_ref(base, span);
        let id = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: slot.offset,
                repr: slot.repr,
            },
            span,
        );
        self.record_type(id, hid);
        Ok(id)
    }

    /// Lower one `let` statement, dispatching on the pattern shape: a simple
    /// binder (record-like initializers bind the frame base and its layout),
    /// the LC3 record destructure (per-field `Load` binds), the `[..rest]`
    /// whole-list bind, or the rejected residue (`Simple(None)` — codegen
    /// errors, never a silent mis-bind).
    pub(super) fn lower_let_stmt(
        &mut self,
        pattern: &hir::Pattern,
        value: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        match &pattern.kind {
            // A bare `let x = e` and the annotated `let x: T = e` bind through
            // the same binder path: the `: T` parses as a `TypeAssert` wrapping
            // the identifier and is irrefutable; the annotation is the BINDER's
            // type (`types.locals`), and `lower_let_binder` coerces the
            // initializer's value into that slot (§1.3 — the one coercion; a
            // bare `let` identity-folds). Mirrors the checker's
            // `TypeAssert { binder }` handling; a binder-less `TypeAssert` (no
            // identifier inner) binds nothing, so it falls to the rejected
            // `Simple(None)` residue below like a wildcard.
            hir::PatternKind::Binder(local)
            | hir::PatternKind::TypeAssert {
                binder: Some(local),
            } => self.lower_let_binder(*local, value, span),
            hir::PatternKind::Variant { subpatterns } => {
                self.lower_destructure(subpatterns, value, span)
            }
            hir::PatternKind::List { elements } => self.lower_let_list(elements, value, span),
            _ => {
                let value = self.lower_expr(value)?;
                let binding = LetBinding::Simple(None);
                self.push_stmt(StmtKind::Let { binding, value }, span);
                Ok(())
            }
        }
    }

    /// Lower a list-shaped `let` pattern. The one irrefutable shape is the
    /// pure `[..rest]` whole-list bind (E0731): over a **list literal** the
    /// pass desugars the literal (LC4) and Simple-binds `rest` to the buffer
    /// word; over any other initializer the [`LetBinding::RestList`] residue
    /// survives for codegen to reject honestly (a list-valued local/param is
    /// deferred with the full list-value slice — the pre-LC4 behavior). Any
    /// refutable shape reduces to `Simple(None)`, rejected likewise.
    fn lower_let_list(
        &mut self,
        elements: &[hir::Pattern],
        value: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        let binding = rest_binding(elements);
        if let LetBinding::RestList(local) = binding
            && matches!(self.hir.expr(value).kind, hir::ExprKind::List { .. })
        {
            let buffer = self.lower_list_value(value)?;
            self.push_stmt(
                StmtKind::Let {
                    binding: LetBinding::Simple(Some(local)),
                    value: buffer,
                },
                span,
            );
            self.local_words.insert(local, 1);
            return Ok(());
        }
        let value = self.lower_expr(value)?;
        self.push_stmt(StmtKind::Let { binding, value }, span);
        Ok(())
    }

    /// Bind `let local = value;`: a record-like initializer binds the frame
    /// base pointer (and tracks the layout so later projections / updates /
    /// destructures lower off it); anything else binds the value's word(s)
    /// and tracks their width for the shape law.
    fn lower_let_binder(
        &mut self,
        local: LocalId,
        value: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        if self.hir_record_like(value) {
            let (base, layout) = self.bound_frame(value, span)?;
            let base_ref = self.local_ref(base, span);
            self.record_type(base_ref, value);
            self.push_stmt(
                StmtKind::Let {
                    binding: LetBinding::Simple(Some(local)),
                    value: base_ref,
                },
                span,
            );
            self.record_locals.insert(local, layout);
            self.local_words.insert(local, 1);
            return Ok(());
        }
        // A list literal bound by `let` is built in the slot's type: its
        // element type, and its bound where the slot writes one.
        if matches!(self.hir.expr(value).kind, hir::ExprKind::List { .. }) {
            let layout = self.slot_list_layout(local, value)?;
            let list = self.lower_list_literal(value, &layout)?;
            self.push_stmt(
                StmtKind::Let {
                    binding: LetBinding::Simple(Some(local)),
                    value: list,
                },
                span,
            );
            return Ok(());
        }
        let value = self.lower_expr(value)?;
        // The `let` slot is the second coercion surface (§1.3/§1.5): the ONE
        // `coerce` entry carries the initializer's value into the binder's
        // written type (`types.locals`): one `ireduce` for a runtime value.
        // A known value that does not fit was refused at check time (E0764,
        // owner ruling 2026-09-29). Identity-folds when the types already
        // agree (every unannotated `let`).
        let from = self
            .builder
            .type_of(value)
            .and_then(|t| self.leaf_repr_of_ty(t));
        let to = self.types.locals.get(&local).cloned();
        let value = self.coerce(value, from, to, span);
        if let Some(repr) = self.floor_repr(value) {
            self.local_words.insert(local, repr.word_count() as usize);
        }
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::Simple(Some(local)),
                value,
            },
            span,
        );
        Ok(())
    }

    /// Desugar the irrefutable record destructure `let R { x, y } = r` (R2c):
    /// materialize the record-like initializer once, then bind each pun
    /// binder with a `Load` at its field's planned offset. The binder's
    /// checked type (the TY6 locals table) rides onto the `Load` node.
    fn lower_destructure(
        &mut self,
        subpatterns: &[hir::Pattern],
        value: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        let binds = self
            .destructure_binds(subpatterns)
            .ok_or(LowerError::Destructure(span))?;
        if !self.hir_record_like(value) {
            return Err(LowerError::Destructure(span));
        }
        let (base, layout) = self.lower_record_like(value)?;
        for (field_name, local, bind_span) in binds {
            let slot = layout
                .field(field_name)
                .cloned()
                .ok_or(LowerError::UnknownField(bind_span))?;
            self.bind_field_load(base, local, slot, bind_span);
        }
        Ok(())
    }

    /// Bind one destructured field: `let <local> = Load(base, slot)`.
    fn bind_field_load(&mut self, base: LocalId, local: LocalId, slot: FieldSlot, span: Span) {
        let addr = self.local_ref(base, span);
        let word_count = slot.repr.word_count() as usize;
        let load = self.builder.alloc(
            ExprKind::Load {
                addr,
                offset: slot.offset,
                repr: slot.repr,
            },
            span,
        );
        if let Some(ty) = self.types.locals.get(&local) {
            self.builder.record_type(load, ty.clone());
        }
        self.push_stmt(
            StmtKind::Let {
                binding: LetBinding::Simple(Some(local)),
                value: load,
            },
            span,
        );
        self.local_words.insert(local, word_count);
    }

    /// The destructure's `(field_name, binder_local, span)` triples: every
    /// sub-pattern must be a pun binder whose interned name (from the
    /// driver-threaded `local_names`) is the destructured field's name; any
    /// other shape — or an empty pattern — fails the whole destructure.
    fn destructure_binds(
        &self,
        subpatterns: &[hir::Pattern],
    ) -> Option<Vec<(Symbol, LocalId, Span)>> {
        if subpatterns.is_empty() {
            return None;
        }
        let mut binds = Vec::with_capacity(subpatterns.len());
        for sub in subpatterns {
            let hir::PatternKind::Binder(local) = sub.kind else {
                return None;
            };
            let &field_name = self.local_names.get(local.0 as usize)?;
            binds.push((field_name, local, sub.span));
        }
        Some(binds)
    }

    /// Plan a frame layout over already-lowered field values, by the shared
    /// [`crate::layout`] shape law (the pass's tracked local widths feed the
    /// `Ref`-to-local case). A field outside the law fails at its own span.
    pub(super) fn plan_lowered_fields(
        &self,
        lowered: &[(Symbol, ExprId, Span)],
    ) -> Result<RecordLayout, LowerError> {
        let mut fields = Vec::with_capacity(lowered.len());
        let mut cursor: u32 = 0;
        for &(name, value, value_span) in lowered {
            let repr = self
                .floor_repr(value)
                .ok_or(LowerError::RecordLayout(value_span))?;
            let width = repr.byte_width();
            fields.push(FieldSlot {
                name,
                offset: cursor,
                repr,
                ty: self.builder.type_of(value).cloned(),
            });
            cursor += width;
        }
        Ok(RecordLayout {
            fields,
            size: cursor,
            crossing: layout::Crossing::ByValue,
        })
    }

    /// Classify one lowered value's frame representation — the shared
    /// [`layout::value_repr`] law over the in-progress body, fed by the
    /// pass's tracked local widths.
    pub(super) fn floor_repr(&self, id: ExprId) -> Option<ValueRepr> {
        let words = |local: LocalId| self.local_words.get(&local).copied();
        layout::value_repr(&self.builder, id, &words)
    }
}
