//! The list tier's desugaring (LC4) — list-literal construction, index-read,
//! and indexed-record-element projection through the memory primitives,
//! replacing the codegen arms that hand-emitted them (`ck_codegen/src/list.rs`
//! shrinks to the mock-region residue).
//!
//! The list local's BINDING and its element STORE live in `list_store` (D1);
//! this file is construction, the index-read, and the element addressing both
//! halves are taken from.
//!
//! A bootstrap list stays the **growable arena-backed interim** (no static
//! `List<T, N>` slot yet — bounded sizing is a later slice): the element
//! buffer is one [`ExprKind::Alloc`] of `slots * stride` bytes (min 1 — a
//! valid, addressable slot for the empty list; `slots` is the literal's
//! element count, or the declared bound for a `let mut` binding — see
//! [`Lowering::lower_list_buffer`]), the stride is the element
//! type's width by the shared [`crate::layout`] frame law, and each element
//! `Store`s at `i * stride`. The buffer's base pointer — bound to a synthetic
//! local — **is** the list value (one word), exactly the shape codegen
//! materialized before LC4:
//!
//! - **construction** `[a, b, c]` — `Alloc` bound to a buffer local + one
//!   [`ExprKind::Store`] per element at its strided offset (a record element
//!   stores per-field at `i * stride + slot.offset`, so it lays out in place);
//! - **index-read** `xs[i]` (literal receiver) — [`ExprKind::Offset`]
//!   (`buffer + i * stride`) + [`ExprKind::Load`] of the element's repr;
//! - **indexed record projection** `xs[i].f` — an `Offset` to the element
//!   base + a `Load` at `f`'s planned offset within the element.
//!
//! An index / projection off a **mock-region** receiver (`s.items[i]`,
//! `l.entries[0].message`) keeps the transitional [`ExprKind::Index`] /
//! [`ExprKind::FieldAccess`] nodes — the E3–E5 residue reads through
//! codegen-owned global handles the pass cannot reach. What is list-shaped but
//! cannot be planned (an element outside the frame law, an index into an
//! empty or record-element list in scalar position) is an honest
//! [`LowerError`], never a guess.

use std::sync::Arc;

use ck_hir::{self as hir, ExprId as HirExprId, LocalId, Symbol};
use ck_span::Span;
use ck_types::Ty;

use crate::floor_ir::{ConstVal, ExprId, ExprKind};
use crate::layout::{Crossing, RecordLayout, ValueRepr};

/// The word count of a list value — the two components `Types.ck` declares:
/// `newtype List<T, size: Size> = (| position: usize, len: usize |)`. Named
/// here so the pass's local-width bookkeeping states the declaration rather
/// than a bare `2`.
pub(super) const DESCRIPTOR_WORDS: usize = 2;

use super::{LowerError, Lowering};

/// The interned names of the mock-state list-mutation methods (slice E4), so
/// the pass can classify a [`hir::ExprKind::MethodCall`] into a
/// [`ListMethod`](crate::floor_ir::ListMethod) without an interner. The driver
/// interns them once and threads them into
/// [`lower_body_with`](super::lower_body_with); a body with no method call
/// lowers with the [`default`](ListMethods::default) empty set.
#[derive(Clone, Copy, Default)]
pub struct ListMethods {
    /// The interned `append` method name, if the driver registered it.
    pub append: Option<Symbol>,
    /// The interned `clear` method name, if the driver registered it.
    pub clear: Option<Symbol>,
}

/// One lowered list element: a plain value, or a record literal's per-field
/// values (stored field-by-field so the element lays out in place).
enum Elem {
    Value(ExprId, Span),
    Record(Vec<(Symbol, ExprId, Span)>),
}

/// The element shape of one desugared list literal — what an index-read loads.
#[derive(Clone)]
pub(super) enum ListShape {
    /// No elements: stride 0, nothing indexable.
    Empty,
    /// Scalar / `String` elements: the load repr (stride = its byte width).
    Scalar(ValueRepr),
    /// Record elements: the shared frame layout (stride = its size).
    Record(Arc<RecordLayout>),
}

impl ListShape {
    /// The element stride in bytes.
    pub(super) fn stride(&self) -> u32 {
        match self {
            Self::Empty => 0,
            Self::Scalar(repr) => repr.byte_width(),
            Self::Record(layout) => layout.size,
        }
    }
}

impl Lowering<'_> {
    /// Lower a list-literal expression: desugar it ([`Self::lower_list_value`])
    /// — except as a bare-root mock `state { }` field initializer, whose
    /// transitional [`ExprKind::List`] node codegen's region init consumes
    /// whole (the LC4 residue rule).
    pub(super) fn lower_list_expr(&mut self, hid: HirExprId) -> Result<ExprId, LowerError> {
        let hir = self.hir;
        let node = hir.expr(hid);
        let hir::ExprKind::List { elements } = &node.kind else {
            return Err(LowerError::ListLayout(node.span));
        };
        if self.bare_root == Some(hid) {
            let kind = ExprKind::List {
                elements: self.lower_all(elements)?,
            };
            let id = self.builder.alloc(kind, node.span);
            self.record_type(id, hid);
            return Ok(id);
        }
        self.lower_list_value(hid)
    }

    /// Lower a list literal in **value position**: build its buffer, then
    /// compose the `(position, len)` descriptor its `Types.ck` declaration
    /// spells — the buffer's base address and the number of elements written.
    ///
    /// The `len` is what makes the list a value rather than an address. Before
    /// it, `xs.value.len` had nowhere to read from, `len`/`is_empty` had nothing
    /// to return, an index past the written elements had nothing to be refused
    /// against, and `[v, ..rest]` had no count to copy — four symptoms of the
    /// one missing word.
    pub(super) fn lower_list_value(&mut self, hid: HirExprId) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let (buffer, count, _shape) = self.lower_list_literal(hid)?;
        let id = self.list_descriptor((buffer, count), span)?;
        self.record_type(id, hid);
        Ok(id)
    }

    /// Compose a list value's flat descriptor from the two words its
    /// declaration names: the element buffer's base address and the element
    /// count.
    ///
    /// The shape is read off the `List` DECLARATION's own row, not off the
    /// literal's checked type — a literal synthesizes `Unknown` (the element
    /// type and the bound are pinned by the binder, not by `[40, 2]`), and
    /// every `List<T, n>` shares the one
    /// `= (| position: usize, len: usize |)` regardless. No row means the
    /// stdlib declared none; that is an honest error, never a guessed pair.
    /// `parts` is `(the element buffer's local, the element count)`.
    pub(super) fn list_descriptor(
        &mut self,
        parts: (LocalId, u32),
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (buffer, count) = parts;
        let layout = self
            .builder
            .list_id()
            .and_then(|id| crate::layout::FloorExprs::record_layout(&self.builder, id))
            .filter(|layout| layout.crossing == Crossing::Flat)
            .ok_or(LowerError::ListLayout(span))?;
        let position = self.local_ref(buffer, span);
        let len = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(i64::from(count))), span);
        Ok(self.builder.alloc(
            ExprKind::FlatValue {
                layout,
                words: vec![position, len],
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

    /// Desugar a list-literal construction: lower the elements in source
    /// order, fix the stride from the first element (all elements share a
    /// type — manifest typing), `Alloc` the buffer (typed with the list's
    /// checked type, for the arena-footprint walk), and store each element at
    /// its strided offset. Returns the buffer's synthetic local + the shape.
    pub(super) fn lower_list_literal(
        &mut self,
        hid: HirExprId,
    ) -> Result<(LocalId, u32, ListShape), LowerError> {
        self.lower_list_buffer(hid, None)
    }

    /// [`Self::lower_list_literal`] over an explicit **reservation**: `reserve`
    /// slots are allocated instead of the literal's element count.
    ///
    /// The reservation is the number of slots that can EVER hold an element,
    /// and that number is a property of the BINDING, not of the literal: an
    /// immutable list is exactly its elements (Law 4 — reserving the declared
    /// `N` for a list nothing can write is slack), while a `let mut` list can
    /// be written at any slot below its declared bound, so its reservation IS
    /// that bound. The element count still becomes the descriptor's `len` —
    /// the FILL LEVEL, distinct from the bound (`gap_selfhost.md` D1).
    pub(super) fn lower_list_buffer(
        &mut self,
        hid: HirExprId,
        reserve: Option<u32>,
    ) -> Result<(LocalId, u32, ListShape), LowerError> {
        let hir = self.hir;
        let node = hir.expr(hid);
        let span = node.span;
        let hir::ExprKind::List { elements } = &node.kind else {
            return Err(LowerError::ListLayout(span));
        };
        let mut lowered = Vec::with_capacity(elements.len());
        for &element in elements {
            lowered.push(self.lower_element(element)?);
        }
        let shape = self.plan_shape(lowered.first())?;
        let stride = shape.stride();
        let count = u32::try_from(elements.len()).unwrap_or(u32::MAX);
        let slots = reserve.unwrap_or(count).max(count);
        let total = stride.saturating_mul(slots).max(1);
        let buffer = self.bind_alloc_const(hid, total, span)?;
        for (i, element) in lowered.iter().enumerate() {
            let base = u32::try_from(i).unwrap_or(u32::MAX).saturating_mul(stride);
            match element {
                Elem::Value(value, value_span) => {
                    self.push_store(buffer, base, *value, *value_span);
                }
                // A record element plans its own fields (they share the first
                // element's frame law) and stores field-by-field in place —
                // the same layout the pre-LC4 codegen writer produced.
                Elem::Record(fields) => {
                    let layout = self.plan_lowered_fields(fields)?;
                    for (slot, (_, value, value_span)) in layout.fields.iter().zip(fields) {
                        self.push_store(buffer, base + slot.offset, *value, *value_span);
                    }
                }
            }
        }
        Ok((buffer, count, shape))
    }

    /// Lower one list element: a headed record literal to its per-field
    /// values, anything else to its single value node. A mixed-union element
    /// would alias its frame pointer into the buffer — the LC5 ABI scope-out,
    /// an honest error.
    fn lower_element(&mut self, element: HirExprId) -> Result<Elem, LowerError> {
        self.reject_payload_value(element)?;
        let hir = self.hir;
        let node = hir.expr(element);
        match &node.kind {
            hir::ExprKind::Record {
                ty: Some(_),
                fields,
            } => {
                let mut lowered = Vec::with_capacity(fields.len());
                for field in fields {
                    let value_span = hir.expr(field.value).span;
                    lowered.push((field.name, self.lower_expr(field.value)?, value_span));
                }
                Ok(Elem::Record(lowered))
            }
            _ => Ok(Elem::Value(self.lower_expr(element)?, node.span)),
        }
    }

    /// The element shape from the (already lowered) first element — the first
    /// fixes the stride and load repr for the whole list.
    fn plan_shape(&self, first: Option<&Elem>) -> Result<ListShape, LowerError> {
        match first {
            None => Ok(ListShape::Empty),
            Some(Elem::Value(value, value_span)) => {
                let repr = self
                    .floor_repr(*value)
                    .ok_or(LowerError::ListLayout(*value_span))?;
                Ok(ListShape::Scalar(repr))
            }
            Some(Elem::Record(fields)) => Ok(ListShape::Record(Arc::new(
                self.plan_lowered_fields(fields)?,
            ))),
        }
    }

    /// Bind a fresh synthetic local to an arena allocation of the constant
    /// `total` bytes, typed with the allocated construct's checked type (the
    /// arena-footprint walk sizes it exactly as it sized the high-level
    /// node). The allocation form is the shared FS5-Arena desugaring
    /// (`alloc_lower`): the [`ExprKind::Alloc`] node on the unarmed paths, a
    /// `Call(Arena::alloc)` + raise check when armed.
    fn bind_alloc_const(
        &mut self,
        hid: HirExprId,
        total: u32,
        span: Span,
    ) -> Result<LocalId, LowerError> {
        let size = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(i64::from(total))), span);
        self.arena_alloc_local(hid, size, span)
    }

    /// Pre-register every list-typed local from the checker's `types.locals`
    /// with the element shape read off its TYPE — the list twin of
    /// [`Self::seed_records`](super::Lowering::seed_records), and it exists for
    /// the same reason, one law over.
    ///
    /// A list **parameter** never runs the body-side `let`-desugaring that
    /// would register it in `list_locals`, so before this, `xs[i]` inside a
    /// callee fell through [`Self::lower_index`]'s two known arms to the
    /// transitional node and died in codegen (`list_param_index`). A literal
    /// carries its element shape in its elements; a parameter has no literal,
    /// so the shape comes from the type argument.
    ///
    /// Scalar elements only. A record-element list has no `ListShape::Record`
    /// seeded here because `record_as_list_element` records that it does not
    /// lower at all yet — seeding it would move that cell by accident.
    pub(super) fn seed_lists(&mut self) {
        let Some(list_id) = self.builder.list_id() else {
            return; // roster unloaded — no id matches, the honest degradation
        };
        let seeds: Vec<(LocalId, ListShape)> = self
            .types
            .locals
            .iter()
            .filter_map(|(&local, ty)| {
                let Ty::Nominal { id, args } = ty else {
                    return None;
                };
                if *id != list_id {
                    return None;
                }
                // `List<T, n>` — the element is the first non-value argument;
                // the `n` is a `Ty::Value` size and carries no repr.
                let elem = args.iter().find(|a| !matches!(a, Ty::Value { .. }))?;
                let repr = crate::layout::value_repr_of_ty(&self.builder, elem)?;
                Some((local, ListShape::Scalar(repr)))
            })
            .collect();
        for (local, shape) in seeds {
            self.list_locals.insert(local, shape);
            // The descriptor's two declared words — NOT one buffer pointer.
            // A list parameter arrives as `(position, len)` exactly as a
            // `String` parameter does, by the same declaration-read law.
            self.local_words.insert(local, DESCRIPTOR_WORDS);
        }
    }

    /// Lower an index-read `xs[i]`: off a **list literal** it desugars to
    /// `Offset` + `Load` of the element repr; off anything else (the
    /// mock-region `List` fields) it keeps the transitional
    /// [`ExprKind::Index`] node for the codegen-owned tier.
    pub(super) fn lower_index(
        &mut self,
        hid: HirExprId,
        receiver: HirExprId,
        index: HirExprId,
    ) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        // Off a list **literal** the buffer is materialized here; off a
        // `let`-bound or parameter list **local** (LC4, the list twin of a
        // record local) the value is the local's descriptor, with the element
        // shape it recorded. Either way what reaches the index is a descriptor
        // VALUE, and its address half is projected the one way.
        if matches!(self.hir.expr(receiver).kind, hir::ExprKind::List { .. }) {
            let (buffer, count, shape) = self.lower_list_literal(receiver)?;
            let list = self.list_descriptor((buffer, count), span)?;
            return self.lower_scalar_index(hid, (list, &shape), index, span);
        }
        if let hir::ExprKind::Ref(hir::Resolution::Local(local)) = &self.hir.expr(receiver).kind
            && let Some(shape) = self.list_locals.get(local).cloned()
        {
            let list = self.local_ref(*local, span);
            self.record_type(list, receiver);
            return self.lower_scalar_index(hid, (list, &shape), index, span);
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

    /// Emit a scalar index-read `xs[i]` off a materialized buffer local + its
    /// element shape: `Offset` (`buffer + i * stride`) + a `Load` of the
    /// element repr. A record element is read via field projection
    /// ([`Self::lower_list_index_field`]); a bare record / empty-list index has
    /// no scalar value — honest, exactly what codegen rejected pre-LC4.
    fn lower_scalar_index(
        &mut self,
        hid: HirExprId,
        list: (ExprId, &ListShape),
        index: HirExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (list, shape) = list;
        let stride = shape.stride();
        let ListShape::Scalar(repr) = shape else {
            return Err(LowerError::ListLayout(span));
        };
        let address = self.element_address(hid, list, index, (stride, span))?;
        let id = self.builder.alloc(
            ExprKind::Load {
                addr: address,
                offset: 0,
                repr: repr.clone(),
            },
            span,
        );
        self.record_type(id, hid);
        Ok(id)
    }

    /// Lower `xs[i].f` where `xs` is a list literal of records: the element's
    /// strided base address + a `Load` at `f`'s planned offset. `parts` is
    /// `(the list literal, the index expression)`.
    pub(super) fn lower_list_index_field(
        &mut self,
        hid: HirExprId,
        parts: (HirExprId, HirExprId),
        field_name: Symbol,
    ) -> Result<ExprId, LowerError> {
        let (list, index) = parts;
        let span = self.hir.expr(hid).span;
        let (buffer, count, shape) = self.lower_list_literal(list)?;
        let ListShape::Record(layout) = &shape else {
            return Err(LowerError::ListLayout(span));
        };
        let slot = layout
            .field(field_name)
            .cloned()
            .ok_or(LowerError::UnknownField(span))?;
        let descriptor = self.list_descriptor((buffer, count), span)?;
        let address = self.element_address(hid, descriptor, index, (shape.stride(), span))?;
        let id = self.builder.alloc(
            ExprKind::Load {
                addr: address,
                offset: slot.offset,
                repr: slot.repr,
            },
            span,
        );
        self.record_type(id, hid);
        Ok(id)
    }

    /// `position + index * stride` — the indexed element's base address, off
    /// the list descriptor's address half ([`Self::descriptor_address`]). The
    /// one address both an element READ and an element STORE (`list_store`)
    /// are taken from, so `xs[i]` names one location in either position.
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
}
