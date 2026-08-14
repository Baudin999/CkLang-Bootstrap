//! The **frame plex** — one function activation laid out as a record.
//!
//! `plan_call_stack.md` §2.1: a frame IS a record whose fields are one
//! activation's parameters, locals and temporaries, each at a compiler-computed
//! `(offset, size)`. That is not a new law — it is `docs/sizes.md:37-40`'s
//! "`let foo: u16 = 12` does not allocate. It **names a slot** whose
//! `(offset, size)` the compiler already knows", and the offsets fall out of
//! the same running Σ [`super::type_size`] already folds.
//!
//! §1.2 of the plan recorded this structure as the thing that did not exist:
//! *"there is no per-function frame layout structure anywhere in the
//! compiler"*. It exists here, and it is the DECLARED half of the frame
//! reconciliation (`ck_driver::compile::frames`) — it carries no machine facts
//! at all. What a register allocator then does with these slots is measured
//! against this layout, never mixed into it.

use crate::Ty;

use super::{TypeLayout, TypeSize, prefix_paths, type_size};

/// One slot of a function frame — a parameter, a body local, or a temporary —
/// at the offset the running Σ placed it at.
///
/// This is `RecordLayout`'s `FieldSlot` (`ck_lower::layout`) spelled over
/// checked types instead of Floor values: the same field-order-contiguous law,
/// because a frame IS a record (`plan_call_stack.md` §2.1, `docs/sizes.md:37-40`
/// — "`let foo: u16 = 12` does not allocate. It **names a slot** whose
/// `(offset, size)` the compiler already knows").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameSlot {
    /// The slot's byte offset from the frame base — the Σ of every slot before
    /// it. `None` once an earlier slot had no calculable size: an offset behind
    /// an unprovable width is not itself proven, and a guessed one would be a
    /// number the compiler cannot defend.
    pub offset: Option<u64>,
    /// This slot's own size, unbounded components and all.
    pub size: TypeSize,
}

/// A function frame as a **plex**: its slots in binding order, each at a
/// computed offset, and the Σ that is the frame's own size.
///
/// The model §1.2 recorded as missing (see the module header).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameLayout {
    /// The slots, in the order the caller supplied them (parameters first — the
    /// checker seeds the binder set from the signature).
    pub slots: Vec<FrameSlot>,
    /// The frame's total: the running Σ of every slot's size.
    pub size: TypeSize,
}

/// Lay out a function frame: each slot takes the next contiguous offset (the
/// running byte sum of the slots before it), by the one record law.
///
/// Contiguous is also aligned: every width this layout can produce is a
/// multiple of the machine word or a sub-word leaf, and `super`'s width
/// reconciliation note owns the day sub-word fields need inter-field padding.
#[must_use]
pub fn frame_layout(locals: &[Ty], layout: &impl TypeLayout) -> FrameLayout {
    let mut out = FrameLayout::default();
    let mut cursor: Option<u64> = Some(0);
    for (i, ty) in locals.iter().enumerate() {
        let mut size = type_size(ty, layout);
        prefix_paths(&mut size.unbounded, &i.to_string());
        let offset = cursor;
        cursor = match (cursor, size.is_bounded()) {
            (Some(at), true) => Some(at.saturating_add(size.bounded_bytes)),
            _ => None,
        };
        out.size.combine(size.clone());
        out.slots.push(FrameSlot { offset, size });
    }
    out
}
