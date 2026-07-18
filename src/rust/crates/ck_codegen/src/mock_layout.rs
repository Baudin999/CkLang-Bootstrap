//! Mock-state **element / scalar layout** vocabulary — the driver-computed
//! shapes `mock_state` lays regions out with, split out of `mock_state.rs` to
//! keep it under the per-crate file-LoC cap (R3). Pure data + layout math; the
//! region allocation/read/mutate code stays in [`super::mock_state`].

use std::sync::Arc;

use ck_hir::Symbol;

use ck_lower::layout::ValueRepr;

use super::value::word_offset;

/// The element layout of a mock-state `List<T>` field, computed by the driver
/// from the declared element type `T` (E3 scalar / E5 record). A **scalar**
/// element is one value shape; a **record** element is its fields in declaration
/// order (each scalar) — the greeter's `List<LogLine>` read-back.
///
/// The scalar shape is the general [`ValueRepr`] the driver settles from the
/// declared type — a leaf at its genuine width ([`ValueRepr::Scalar`], the ONE
/// generic sub-word law), the `(ptr, len)` `String` pair, or a bare-variant tag
/// — never a 4-bucket enum: codegen reads widths / Cranelift types off the repr
/// via the one generic law ([`ck_lower::layout`]).
#[derive(Clone)]
pub enum ElemLayout {
    /// A scalar / `String` / variant element, at its settled [`ValueRepr`].
    Scalar(ValueRepr),
    /// A record element: its fields in declaration order, each a scalar shape.
    Record(Vec<ElemField>),
}

/// One record-element field the driver lifted (E5): its name (to match a
/// projection) and its scalar [`ValueRepr`].
#[derive(Clone)]
pub struct ElemField {
    pub name: Symbol,
    pub kind: ValueRepr,
}

/// The runtime element info of a `List` state field, recorded at layout time so a
/// later `xs[i]` read reaches the arena buffer this field's pointer word
/// addresses: the element **stride** (bytes) plus its read shape — a scalar
/// [`FieldRepr`] (E3) or a record's field slots (E5).
#[derive(Clone)]
pub(super) struct ListElem {
    pub stride: u32,
    pub kind: ElemKind,
}

/// A list element's read shape: a single scalar / `String` / variant value (E3),
/// or a record laid out as field slots (E5, `s.entries[0].message`).
#[derive(Clone)]
pub(super) enum ElemKind {
    Scalar(ValueRepr),
    Record(Arc<Vec<RecordSlot>>),
}

/// One record-element field slot within the element buffer (E5): its name, byte
/// offset from the element base, and its scalar [`ValueRepr`].
#[derive(Clone)]
pub(super) struct RecordSlot {
    pub name: Symbol,
    pub offset: i32,
    pub repr: ValueRepr,
}

/// Lower a driver [`ElemLayout`] into a runtime [`ListElem`]: a scalar element is
/// its `ValueRepr` + width; a record element lays its fields out contiguously
/// (offset = running byte sum — widths from [`ck_lower::layout`], the one frame
/// law), recording each slot's `(name, offset, repr)` for read-back and the
/// summed stride.
pub(super) fn elem_from_layout(layout: &ElemLayout) -> ListElem {
    match layout {
        ElemLayout::Scalar(repr) => ListElem {
            stride: repr.byte_width(),
            kind: ElemKind::Scalar(repr.clone()),
        },
        ElemLayout::Record(fields) => {
            let mut slots = Vec::with_capacity(fields.len());
            let mut cursor: u32 = 0;
            for field in fields {
                let repr = field.kind.clone();
                let width = repr.byte_width();
                slots.push(RecordSlot {
                    name: field.name,
                    offset: word_offset(cursor),
                    repr,
                });
                cursor += width;
            }
            ListElem {
                stride: cursor.max(1),
                kind: ElemKind::Record(Arc::new(slots)),
            }
        }
    }
}
