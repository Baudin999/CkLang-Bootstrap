//! Mock-state **element / scalar layout** vocabulary — the driver-computed
//! shapes `mock_state` lays regions out with, split out of `mock_state.rs` to
//! keep it under the per-crate file-LoC cap (R3). Pure data + layout math; the
//! region allocation/read/mutate code stays in [`super::mock_state`].

use std::sync::Arc;

use cranelift_codegen::ir::Type;

use ck_hir::Symbol;

use super::record::{FieldRepr, word_offset};

/// A scalar / `String` / variant element or record-field shape, computed by the
/// **driver** from a declared type (`docs/impl/runtime/R6-mocked-effects.md`,
/// E5). The driver holds the type info (`ck_types` / the interner's record +
/// `data` tables); codegen only turns the kind into a [`FieldRepr`] and the
/// static-frame widths, so `ck_lower` needs no nominal-lookup dependency. `Int`
/// is one `i64`, `Str` the `(ptr, len)` pair, `Variant` the one-`i64` tag.
#[derive(Clone, Copy, Debug)]
pub enum ScalarKind {
    Int,
    Str,
    Variant,
}

impl ScalarKind {
    /// This scalar's codegen [`FieldRepr`] — the shared static-frame representation
    /// (its store/load word list + byte width). Reused by the FS4 `Memory`
    /// machine-op leaves: `load<T>`'s Cranelift value type and `size_of<T>`'s byte
    /// width both come from `T`'s repr.
    pub(super) fn field_repr(self) -> FieldRepr {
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
    Scalar(FieldRepr),
    Record(Arc<Vec<RecordSlot>>),
}

/// One record-element field slot within the element buffer (E5): its name, byte
/// offset from the element base, and its scalar [`FieldRepr`].
#[derive(Clone, Copy)]
pub(super) struct RecordSlot {
    pub name: Symbol,
    pub offset: i32,
    pub repr: FieldRepr,
}

/// Convert a driver-computed [`ScalarKind`] to its codegen [`FieldRepr`].
pub(super) fn scalar_repr(kind: ScalarKind) -> FieldRepr {
    match kind {
        ScalarKind::Int => FieldRepr::Int,
        ScalarKind::Str => FieldRepr::Str,
        ScalarKind::Variant => FieldRepr::Variant,
    }
}

/// The byte width of one scalar [`FieldRepr`] in the static-frame layout.
pub(super) fn repr_width(repr: FieldRepr, pointer: Type) -> u32 {
    repr.value_types(pointer).iter().map(|t| t.bytes()).sum()
}

/// Lower a driver [`ElemLayout`] into a runtime [`ListElem`]: a scalar element is
/// its `FieldRepr` + width; a record element lays its fields out contiguously
/// (offset = running byte sum, the same static-frame law records use), recording
/// each slot's `(name, offset, repr)` for read-back and the summed stride.
pub(super) fn elem_from_layout(layout: &ElemLayout, pointer: Type) -> ListElem {
    match layout {
        ElemLayout::Scalar(kind) => {
            let repr = scalar_repr(*kind);
            ListElem {
                stride: repr_width(repr, pointer),
                kind: ElemKind::Scalar(repr),
            }
        }
        ElemLayout::Record(fields) => {
            let mut slots = Vec::with_capacity(fields.len());
            let mut cursor: u32 = 0;
            for field in fields {
                let repr = scalar_repr(field.kind);
                slots.push(RecordSlot {
                    name: field.name,
                    offset: word_offset(cursor),
                    repr,
                });
                cursor += repr_width(repr, pointer);
            }
            ListElem {
                stride: cursor.max(1),
                kind: ElemKind::Record(Arc::new(slots)),
            }
        }
    }
}
