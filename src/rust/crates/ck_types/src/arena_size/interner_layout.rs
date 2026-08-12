//! The [`TypeLayout`] adapter over the real interner + type-stage tables — the
//! driver-consumable half of the arena-size calculation.
//!
//! Split out of the parent module purely for size (architectural rule R3's
//! per-file line-count cap): the composition core answers "how do these compose",
//! this file answers "where do the layout facts come from". `FS5`'s `--mem`
//! builds one of these and calls
//! [`type_size`](super::type_size) / [`arena_size`](super::arena_size).
//! `ck_lower` never sees it (the split-by-responsibility lock — the driver
//! threads the number down if codegen ever needs it).

use ck_hir::{Interner, TypeId};

use super::TypeLayout;
use crate::{FieldTypeTable, PayloadTypeTable, Ty};

/// The [`TypeLayout`] implementation over the real interner + type-stage tables.
/// This is the driver-consumable adapter: FS5's `--mem` builds one of these and
/// calls [`type_size`] / [`arena_size`]. `ck_lower` never sees it (the
/// split-by-responsibility lock — the driver threads the number down if codegen
/// ever needs it).
pub struct InternerLayout<'a> {
    interner: &'a Interner,
    field_types: &'a FieldTypeTable,
    payloads: &'a PayloadTypeTable,
    list_id: Option<TypeId>,
}

impl<'a> InternerLayout<'a> {
    /// Build the adapter. `list_id` is the built-in `List` type's handle,
    /// resolved by the caller through module scope (as `ck_types::lift` does);
    /// `None` when no `List` type is in scope. In that case a `List` nominal is
    /// neither a known list, nor a variant, nor a *declared record* (the builtin
    /// `List` is not registered via `register_record_fields`), so it falls to
    /// the opaque arm and reads as unbounded ([`UnboundedReason::Opaque`]) —
    /// never a fabricated `0`, the same honest degradation the lift suffers.
    #[must_use]
    pub fn new(
        interner: &'a Interner,
        field_types: &'a FieldTypeTable,
        payloads: &'a PayloadTypeTable,
        list_id: Option<TypeId>,
    ) -> Self {
        Self {
            interner,
            field_types,
            payloads,
            list_id,
        }
    }
}

impl TypeLayout for InternerLayout<'_> {
    fn is_list(&self, id: TypeId) -> bool {
        self.list_id == Some(id)
    }

    fn variant_arity(&self, id: TypeId) -> Option<usize> {
        let parent = self.interner.variant_parent(id)?;
        let info = self.interner.data_info(parent)?;
        info.variants
            .iter()
            .find(|v| v.type_id == id)
            .map(|v| v.payload_arity)
    }

    fn variant_payload(&self, id: TypeId, args: &[Ty]) -> Vec<Ty> {
        self.payloads.instantiate(id, args).unwrap_or_default()
    }

    fn record_fields(&self, id: TypeId) -> Vec<(String, Ty)> {
        self.interner
            .record_fields(id)
            .iter()
            .map(|fid| {
                let name = self
                    .interner
                    .resolve(self.interner.field_data(*fid).name)
                    .to_owned();
                // A field with no collected type reads `Unknown` (fail-soft →
                // reported unbounded), never a fabricated size.
                let ty = self
                    .field_types
                    .type_of(*fid)
                    .cloned()
                    .unwrap_or(Ty::Unknown);
                (name, ty)
            })
            .collect()
    }

    fn leaf_width(&self, id: TypeId) -> Option<u64> {
        self.interner
            .leaf_repr(id)
            .map(|r| u64::from(r.byte_width()))
    }

    fn is_record(&self, id: TypeId) -> bool {
        // The one interner fact: `id` was declared a `record` (via
        // `register_record_fields`, which marks even a fieldless record). A
        // `newtype` / `type` alias / `data` type is a bare `alloc_type` with no
        // such registration → not a record → the opaque arm reports it.
        self.interner.is_record(id)
    }

    fn type_name(&self, id: TypeId) -> String {
        self.interner
            .resolve(self.interner.type_data(id).name)
            .to_owned()
    }

    fn is_string(&self, id: TypeId) -> bool {
        self.interner.string_id() == Some(id)
    }

    fn is_empty_string(&self, id: TypeId) -> bool {
        self.interner.empty_string_id() == Some(id)
    }

    fn newtype_rep(&self, id: TypeId) -> Vec<(String, Ty)> {
        // `EmptyString` is `String`'s empty inhabitant — ONE shape, per
        // `Interner::is_string_or_empty` — but it is declared
        // `record EmptyString {}`, so it registers no representation of its
        // own. It reads the descriptor off the `String` declaration it is the
        // empty case of, rather than carrying a second copy of the width.
        let id = if self.interner.empty_string_id() == Some(id) {
            self.interner.string_id().unwrap_or(id)
        } else {
            id
        };
        self.interner
            .newtype_rep(id)
            .iter()
            .map(|fid| {
                let name = self
                    .interner
                    .resolve(self.interner.field_data(*fid).name)
                    .to_owned();
                // A component with no collected type reads `Unknown` (fail-soft
                // → reported unbounded), never a fabricated size — the same
                // rule `record_fields` applies to a field.
                let ty = self
                    .field_types
                    .type_of(*fid)
                    .cloned()
                    .unwrap_or(Ty::Unknown);
                (name, ty)
            })
            .collect()
    }
}
