//! The list tier's **construction** (LC4) — list-literal building and the
//! `(position, len)` descriptor composed over it, through the memory primitives
//! that replaced the codegen arms which hand-emitted them
//! (`ck_codegen/src/list.rs` shrinks to the mock-region residue).
//!
//! The list tier is three files, one act each: this one WRITES a buffer,
//! `list_slot` names an element's address and both READS one out of a buffer
//! and WRITES one back into it (D1), and it also binds the list local that
//! carries the element shape those two consult. One address there, so a slot
//! written here is the slot both of them name.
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
//! **construction** `[a, b, c]` — `Alloc` bound to a buffer local + one
//! [`ExprKind::Store`] per element at its strided offset. A **record** element
//! stores per-FIELD at `i * stride + slot.offset` so it lays out in place, and
//! the slot is the one its element type's declared row gives the field's NAME
//! ([`Lowering::element_frame`]) — the row is the layout `list_slot`'s
//! projection and every `fn` boundary already assume, and the write has to
//! agree with the readers rather than with the literal's spelling.
//!
//! What is list-shaped but cannot be planned (an element outside the frame law,
//! a row-less element type whose fields do not plan) is an honest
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
/// values under the frame layout its element type settles (stored field-by-field
/// so the element lays out in place).
enum Elem {
    Value(ExprId, Span),
    Record {
        /// The element frame every field is written into —
        /// [`Lowering::element_frame`]'s answer, so the WRITE lands on the same
        /// bytes a read projects from.
        layout: Arc<RecordLayout>,
        fields: Vec<(Symbol, ExprId, Span)>,
    },
}

/// The element shape of one desugared list literal — what an index-read yields.
#[derive(Clone)]
pub(super) enum ListShape {
    /// No elements: stride 0, nothing indexable.
    Empty,
    /// Scalar / `String` elements: the load repr (stride = its byte width).
    Scalar(ValueRepr),
    /// Record elements: the shared frame layout (stride = its size). The element
    /// is a FRAME laid out in place inside the buffer, so its strided address
    /// **is** its value — see [`Lowering::lower_element_read`].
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
    /// Lower a list literal in **value position**: build its buffer, then
    /// compose the `(position, len)` descriptor its `Types.ck` declaration
    /// spells — the buffer's base address and the number of elements written.
    ///
    /// Every list literal takes this path, a body root included. Until
    /// 2026-09-29 a bare (non-`Block`) root kept the transitional
    /// [`ExprKind::List`] node for the mock `state { }` field initializer, but
    /// an expression-bodied `fn f() -> List<Int, 4> = [1, 2, 3, 4]` has a bare
    /// root too, and it reached codegen's mock-region tier and died at
    /// `codegen: Backend`. No driver path lowers a mock field initializer today
    /// (`mock_states: &[]`, effect-mock wiring #45), so the exception served
    /// only the fns it broke.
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
        let len = self
            .builder
            .alloc(ExprKind::Const(ConstVal::int_word(i64::from(count))), span);
        self.list_descriptor_of(buffer, len, span)
    }

    /// The `(position, len)` descriptor over `buffer` with a `len` word the
    /// caller computed — a literal's constant count ([`Self::list_descriptor`])
    /// or a `let mut` list's current length (`list_slot`).
    pub(super) fn list_descriptor_of(
        &mut self,
        buffer: LocalId,
        len: ExprId,
        span: Span,
    ) -> Result<ExprId, LowerError> {
        let layout = self
            .builder
            .list_id()
            .and_then(|id| crate::layout::TypeShapes::record_layout(&self.builder, id))
            .filter(|layout| layout.crossing == Crossing::Flat)
            .ok_or(LowerError::ListLayout(span))?;
        let position = self.local_ref(buffer, span);
        Ok(self.builder.alloc(
            ExprKind::FlatValue {
                layout,
                words: vec![position, len],
            },
            span,
        ))
    }

    /// Desugar a list-literal construction: lower the elements in source
    /// order, fix the stride from the first element (all elements share a
    /// type — manifest typing), `Alloc` the buffer (typed with the list's
    /// checked type, for the arena-footprint walk), and store each element at
    /// its strided offset. Returns the buffer's synthetic local + the shape.
    ///
    /// The element type is the literal's own CHECKED one: its self-type for a
    /// bare `[1, 2]` (every element coerces by identity), and the written
    /// target for `[1, 2, 3, 4]::List<byte, 4>`, which the checker accepted
    /// element by element. So a coerced literal is laid out at the target's
    /// stride wherever it lands, a `let`, an argument or a `fn` result.
    pub(super) fn lower_list_literal(
        &mut self,
        hid: HirExprId,
    ) -> Result<(LocalId, u32, ListShape), LowerError> {
        let own = self
            .types
            .types
            .get(&hid)
            .and_then(|ty| self.list_element_ty(ty));
        self.lower_list_buffer(hid, (None, own))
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
    ///
    /// `slot` is `(reserve, the slot's element type)`. The element type is the
    /// one a `let` slot WROTE (`List<byte, 4>`), or the literal's own checked
    /// type off a `::` coercion ([`Self::lower_list_literal`]), and when present every scalar
    /// element rides the ONE [`Self::coerce`] entry into it before it is
    /// stored: the `let` slot is a coercion surface (§1.3), and for a list the
    /// coercion is element-wise. The literal self-types its elements (`[1, 2]`
    /// is `List<Int, 2>`), so without this the buffer was laid out at the
    /// SELF-type's stride (8) while every other reader of the binding (a later
    /// `let ys = xs`, a parameter, a `fn` result) reads it at the SLOT's
    /// (`seed_lists`, stride 1): two layouts for one list, and a silent wrong
    /// answer at the first boundary.
    pub(super) fn lower_list_buffer(
        &mut self,
        hid: HirExprId,
        slot: (Option<u32>, Option<Ty>),
    ) -> Result<(LocalId, u32, ListShape), LowerError> {
        let (reserve, slot_elem) = slot;
        let hir = self.hir;
        let node = hir.expr(hid);
        let span = node.span;
        let hir::ExprKind::List { elements } = &node.kind else {
            return Err(LowerError::ListLayout(span));
        };
        let mut lowered = Vec::with_capacity(elements.len());
        for &element in elements {
            let elem = self.lower_element(element)?;
            lowered.push(self.coerce_element(element, elem, slot_elem.as_ref()));
        }
        let shape = self.plan_shape(lowered.first())?;
        let stride = shape.stride();
        let count = u32::try_from(elements.len()).unwrap_or(u32::MAX);
        let slots = reserve.unwrap_or(count).max(count);
        // Law 1: a reservation the byte count cannot hold is refused, never
        // truncated, or the write guard's capacity would outrun the buffer.
        let total = stride
            .checked_mul(slots)
            .ok_or(LowerError::ListLayout(span))?
            .max(1);
        let buffer = self.bind_alloc_const(hid, total, span)?;
        for (i, element) in lowered.iter().enumerate() {
            let base = u32::try_from(i).unwrap_or(u32::MAX).saturating_mul(stride);
            match element {
                Elem::Value(value, value_span) => {
                    self.push_store(buffer, base, *value, *value_span);
                }
                // A record element stores field-by-field in place, each field
                // into the slot the element frame gives its NAME — not the slot
                // its position in the literal would give it. Written by name,
                // the buffer's bytes are the declared row whatever order the
                // source spelled the fields in, which is the order every reader
                // of the element assumes ([`Self::element_frame`]).
                //
                // Every element writes the frame `stride` was taken from, never
                // its own: the elements share one type, so they share one
                // layout, and a per-element layout is how a second element
                // would come to straddle the slot boundary.
                Elem::Record { fields, .. } => {
                    let ListShape::Record(layout) = &shape else {
                        return Err(LowerError::ListLayout(span));
                    };
                    for (name, value, value_span) in fields {
                        let slot = layout
                            .field(*name)
                            .ok_or(LowerError::UnknownField(*value_span))?;
                        let offset = base + slot.offset;
                        self.push_store(buffer, offset, *value, *value_span);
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
                let layout = self.element_frame(element, &lowered)?;
                Ok(Elem::Record {
                    layout,
                    fields: lowered,
                })
            }
            _ => Ok(Elem::Value(self.lower_expr(element)?, node.span)),
        }
    }

    /// Carry one lowered scalar element into the slot's element type `to` —
    /// the element-wise half of the `let` slot's coercion
    /// ([`Self::lower_list_buffer`]). A record element, or no written slot
    /// type, passes through untouched; a non-leaf pair folds to identity inside
    /// [`Self::coerce`] itself.
    fn coerce_element(&mut self, element: HirExprId, elem: Elem, to: Option<&Ty>) -> Elem {
        let Elem::Value(value, span) = elem else {
            return elem;
        };
        let from = self
            .types
            .types
            .get(&element)
            .and_then(|t| self.leaf_repr_of_ty(t));
        Elem::Value(self.coerce(value, from, to.cloned(), span), span)
    }

    /// The element type `T` of a `List<T, n>` type: its first non-value
    /// argument (the `n` is a `Ty::Value` size and names no element). `None`
    /// for any type that is not the `List` nominal.
    pub(super) fn list_element_ty(&self, ty: &Ty) -> Option<Ty> {
        let Ty::Nominal { id, args } = ty else {
            return None;
        };
        if Some(*id) != self.builder.list_id() {
            return None;
        }
        args.iter()
            .find(|a| !matches!(a, Ty::Value { .. }))
            .cloned()
    }

    /// The frame one **record element** lays out under: its element type's
    /// declared ABI row (`record_seed`) when it has one, else the literal's own
    /// field plan.
    ///
    /// The row, not the literal's field order, is what makes the element
    /// readable. A record element is reached three ways — the buffer WRITE
    /// ([`Self::lower_list_buffer`]), the `xs[i].f` projection, and `xs[i]`
    /// handed on as a record VALUE (whose address binds under the row,
    /// `record_seed`) — and all three have to name the same byte. The row is
    /// the only one of the three layouts the other two can see, so it is the one
    /// the write obeys. Planning from the literal instead makes
    /// `[R { b: 1, a: 2 }]` write `b` into the first slot while every reader
    /// looks for `a` there.
    ///
    /// A row-less element type (a generic record) keeps the literal plan, which
    /// is self-consistent for the one reader that can then exist — the
    /// projection off this same shape.
    fn element_frame(
        &self,
        element: HirExprId,
        lowered: &[(Symbol, ExprId, Span)],
    ) -> Result<Arc<RecordLayout>, LowerError> {
        if let Some(row) = self
            .types
            .types
            .get(&element)
            .and_then(|ty| self.record_layout_of_ty(ty))
        {
            return Ok(row);
        }
        Ok(Arc::new(self.plan_lowered_fields(lowered)?))
    }

    /// The element shape from the (already lowered) first element — the first
    /// fixes the stride and the read for the whole list.
    ///
    /// A record-shaped [`Elem::Value`] (a record-returning call, a tuple
    /// literal) stays [`ListShape::Scalar`] over its `ValueRepr::Record`: those
    /// elements are written and read through the codegen record-value tier
    /// (`named_tuple_list_element`), and that tier is not this slice's to move.
    fn plan_shape(&self, first: Option<&Elem>) -> Result<ListShape, LowerError> {
        match first {
            None => Ok(ListShape::Empty),
            Some(Elem::Value(value, value_span)) => {
                let repr = self
                    .floor_repr(*value)
                    .ok_or(LowerError::ListLayout(*value_span))?;
                Ok(ListShape::Scalar(repr))
            }
            Some(Elem::Record { layout, .. }) => Ok(ListShape::Record(Arc::clone(layout))),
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
    /// A **record** element type seeds [`ListShape::Record`] off its declared
    /// ABI row — the very same row a literal's elements are written under
    /// ([`Self::element_frame`]), which is what makes a parameter's elements
    /// readable at all: the caller wrote the row, the callee reads the row. A
    /// row-less element type (a tuple, a `newtype`'s flat descriptor) keeps the
    /// `Scalar` seed over its repr, which is the shape its literal takes too.
    pub(super) fn seed_lists(&mut self) {
        // A roster with no `List` loaded matches no type in
        // `list_element_ty`, the honest degradation: nothing is seeded.
        let seeds: Vec<(LocalId, ListShape)> = self
            .types
            .locals
            .iter()
            .filter_map(|(&local, ty)| {
                let elem = self.list_element_ty(ty)?;
                if let Some(row) = self.record_layout_of_ty(&elem) {
                    return Some((local, ListShape::Record(row)));
                }
                let repr = crate::layout::value_repr_of_ty(&self.builder, &elem)?;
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
}
