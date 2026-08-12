//! The list tier's desugaring (LC4) — list-literal construction, index-read,
//! and indexed-record-element projection through the memory primitives,
//! replacing the codegen arms that hand-emitted them (`ck_codegen/src/list.rs`
//! shrinks to the mock-region residue).
//!
//! A bootstrap list stays the **growable arena-backed interim** (no static
//! `List<T, N>` slot yet — bounded sizing is a later slice): the element
//! buffer is one [`ExprKind::Alloc`] of `count * stride` bytes (min 1 — a
//! valid, addressable slot for the empty list), the stride is the element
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
use ck_types::Ty;
use ck_span::Span;

use crate::floor_ir::{ConstVal, ExprId, ExprKind};
use crate::layout::{RecordLayout, ValueRepr};

use super::{LowerError, Lowering};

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

    /// Lower a list literal in **value position**: build its buffer and yield
    /// a reference to the buffer local — the one-word list value (the same
    /// buffer-pointer word codegen materialized pre-LC4).
    pub(super) fn lower_list_value(&mut self, hid: HirExprId) -> Result<ExprId, LowerError> {
        let span = self.hir.expr(hid).span;
        let (buffer, _shape) = self.lower_list_literal(hid)?;
        let id = self.local_ref(buffer, span);
        self.record_type(id, hid);
        Ok(id)
    }

    /// Desugar a list-literal construction: lower the elements in source
    /// order, fix the stride from the first element (all elements share a
    /// type — manifest typing), `Alloc` the buffer (typed with the list's
    /// checked type, for the arena-footprint walk), and store each element at
    /// its strided offset. Returns the buffer's synthetic local + the shape.
    pub(super) fn lower_list_literal(
        &mut self,
        hid: HirExprId,
    ) -> Result<(LocalId, ListShape), LowerError> {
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
        let total = stride.saturating_mul(count).max(1);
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
        Ok((buffer, shape))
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
            self.local_words.insert(local, 1);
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
        // `let`-bound list **local** (LC4, the list twin of a record local)
        // the buffer is the local itself, with the element shape it recorded.
        if matches!(self.hir.expr(receiver).kind, hir::ExprKind::List { .. }) {
            let (buffer, shape) = self.lower_list_literal(receiver)?;
            return self.lower_scalar_index(hid, (buffer, &shape), index, span);
        }
        if let hir::ExprKind::Ref(hir::Resolution::Local(local)) = &self.hir.expr(receiver).kind
            && let Some(shape) = self.list_locals.get(local).cloned()
        {
            let buffer = *local;
            return self.lower_scalar_index(hid, (buffer, &shape), index, span);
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

    /// Bind `let local = [ … ]`: materialize the list literal's buffer, bind
    /// the local to its base-pointer word, and record the element shape on the
    /// local (the list twin of a record local, `record_lower`) so a later
    /// `local[i]` desugars off it. The bare-root mock `state {}` list keeps its
    /// transitional node, but that is a body root, never a `let` initializer.
    pub(super) fn lower_let_list_binder(
        &mut self,
        local: LocalId,
        value: HirExprId,
        span: Span,
    ) -> Result<(), LowerError> {
        let (buffer, shape) = self.lower_list_literal(value)?;
        let buf_ref = self.local_ref(buffer, span);
        self.record_type(buf_ref, value);
        self.push_stmt(
            crate::floor_ir::StmtKind::Let {
                binding: crate::floor_ir::LetBinding::Simple(Some(local)),
                value: buf_ref,
            },
            span,
        );
        self.list_locals.insert(local, shape);
        self.local_words.insert(local, 1);
        Ok(())
    }

    /// Emit a scalar index-read `xs[i]` off a materialized buffer local + its
    /// element shape: `Offset` (`buffer + i * stride`) + a `Load` of the
    /// element repr. A record element is read via field projection
    /// ([`Self::lower_list_index_field`]); a bare record / empty-list index has
    /// no scalar value — honest, exactly what codegen rejected pre-LC4.
    fn lower_scalar_index(
        &mut self,
        hid: HirExprId,
        buffer: (LocalId, &ListShape),
        index: HirExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let (buffer, shape) = buffer;
        let stride = shape.stride();
        let ListShape::Scalar(repr) = shape else {
            return Err(LowerError::ListLayout(span));
        };
        let address = self.element_address(buffer, index, stride, span)?;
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
        let (buffer, shape) = self.lower_list_literal(list)?;
        let ListShape::Record(layout) = &shape else {
            return Err(LowerError::ListLayout(span));
        };
        let slot = layout
            .field(field_name)
            .cloned()
            .ok_or(LowerError::UnknownField(span))?;
        let address = self.element_address(buffer, index, shape.stride(), span)?;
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

    /// `buffer + index * stride` — the indexed element's base address.
    fn element_address(
        &mut self,
        buffer: LocalId,
        index: HirExprId,
        stride: u32,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let idx = self.lower_expr(index)?;
        let base = self.local_ref(buffer, span);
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
