//! Mock-state **element / scalar layout** vocabulary — the driver-computed
//! shapes `mock_state` lays regions out with, split out of `mock_state.rs` to
//! keep it under the per-crate file-LoC cap (R3). Pure data + layout math; the
//! region allocation/read/mutate code stays in [`super::mock_state`].

use std::sync::Arc;

use ck_hir::Symbol;

use ck_lower::layout::ValueRepr;

use super::value::word_offset;

/// A scalar / `String` / variant element or record-field shape, computed by the
/// **driver** from a declared type (`docs/impl/runtime/R6-mocked-effects.md`,
/// E5). The driver holds the type info (`ck_types` / the interner's record +
/// `data` tables); codegen only turns the kind into a [`ValueRepr`] and reads
/// the static-frame widths from [`ck_lower::layout`], so no width is derived
/// here. `Int` is one `i64`, `Str` the `(ptr, len)` pair, `Variant` the
/// one-`i64` tag.
#[derive(Clone, Copy, Debug)]
pub enum ScalarKind {
    Int,
    Str,
    Variant,
    /// The `U8` byte width (MA1.4, the third `Memory` machine-op width):
    /// `load::<u8>` zero-extends into the i64 word, `store::<u8>` truncates
    /// to the low byte, `size_of::<u8>` = 1, `handle_at::<u8>` is the same
    /// raw byte-offset add every width uses.
    Byte,
}

impl ScalarKind {
    /// This scalar's [`ValueRepr`] — the shared static-frame representation
    /// (its store/load word list + byte width). Reused by the FS4 `Memory`
    /// machine-op leaves: `load<T>`'s Cranelift value type and a store operand's byte
    /// width both come from `T`'s repr.
    pub(super) fn field_repr(self) -> ValueRepr {
        scalar_repr(self)
    }
}

/// The element layout of a mock-state `List<T>` field, computed by the driver
/// from the declared element type `T` (E3 scalar / E5 record). A **scalar**
/// element is one value shape; a **record** element is its fields in declaration
/// order (each scalar) — the greeter's `List<LogLine>` read-back.
#[derive(Clone)]
pub enum ElemLayout {
    /// A scalar / `String` / variant element.
    Scalar(ScalarKind),
    /// A record element: its fields in declaration order, each a scalar shape.
    Record(Vec<ElemField>),
}

/// One record-element field the driver lifted (E5): its name (to match a
/// projection) and its scalar shape.
#[derive(Clone)]
pub struct ElemField {
    pub name: Symbol,
    pub kind: ScalarKind,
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

/// Convert a driver-computed [`ScalarKind`] to its [`ValueRepr`].
pub(super) fn scalar_repr(kind: ScalarKind) -> ValueRepr {
    match kind {
        ScalarKind::Int => ValueRepr::Int,
        ScalarKind::Str => ValueRepr::Str,
        ScalarKind::Variant => ValueRepr::Variant,
        ScalarKind::Byte => ValueRepr::Byte,
    }
}

/// Lower a driver [`ElemLayout`] into a runtime [`ListElem`]: a scalar element is
/// its `ValueRepr` + width; a record element lays its fields out contiguously
/// (offset = running byte sum — widths from [`ck_lower::layout`], the one frame
/// law), recording each slot's `(name, offset, repr)` for read-back and the
/// summed stride.
pub(super) fn elem_from_layout(layout: &ElemLayout) -> ListElem {
    match layout {
        ElemLayout::Scalar(kind) => {
            let repr = scalar_repr(*kind);
            ListElem {
                stride: repr.byte_width(),
                kind: ElemKind::Scalar(repr),
            }
        }
        ElemLayout::Record(fields) => {
            let mut slots = Vec::with_capacity(fields.len());
            let mut cursor: u32 = 0;
            for field in fields {
                let repr = scalar_repr(field.kind);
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
