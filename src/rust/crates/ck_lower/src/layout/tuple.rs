//! The **tuple** frame law — the positional spelling of the record-field law
//! (`plan_values_02.md` §2a), split from [`super`] to hold it under the crate's
//! R3 per-file cap.
//!
//! A tuple has no declaration, so — like the sibling [`super::union`] frame — it
//! is planned from the type itself. That is the whole seam: [`super::ty_repr`]
//! decides a NOMINAL's shape by reading the driver's rows, and a STRUCTURAL
//! type's shape by planning it here.

use std::sync::Arc;

use ck_hir::Symbol;
use ck_types::Ty;

use super::{Crossing, FieldSlot, RecordLayout, TypeShapes, ty_repr};

/// Plan a **tuple**'s frame layout as the positional spelling of the record-field
/// law ([`super::plan_record_fields`]): each component takes the next contiguous
/// slot (offset = the running byte sum before it), its representation resolved by
/// the same [`ty_repr`] the record fields use — a scalar its width, a `String` the
/// pair, a nested record / tuple its own flattened slots (recurse). `None` when
/// any component is outside the value law. Each component arrives paired with
/// its slot NAME: a positional [`Ty::Tuple`] passes the never-read placeholder
/// `Symbol(0)` (addressed positionally, the union-frame convention), a named
/// [`Ty::NamedTuple`] passes its label so `v.name` projects by name — one law,
/// two spellings (`plan_values_02.md` §2a). Layout is positional regardless.
pub(super) fn plan_tuple<'t>(
    exprs: &impl TypeShapes,
    components: impl Iterator<Item = (Symbol, &'t Ty)>,
) -> Option<Arc<RecordLayout>> {
    let mut fields = Vec::new();
    let mut cursor: u32 = 0;
    for (name, comp) in components {
        let repr = ty_repr(exprs, Some(comp))?;
        let width = repr.byte_width();
        fields.push(FieldSlot {
            name,
            offset: cursor,
            repr,
            ty: Some(comp.clone()),
        });
        cursor += width;
    }
    Some(Arc::new(RecordLayout {
        fields,
        size: cursor,
        crossing: Crossing::ByValue,
    }))
}
