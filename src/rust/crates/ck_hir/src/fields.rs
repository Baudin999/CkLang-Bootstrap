//! Field arena + per-owner field side-tables (the `TY4c` prerequisite).
//!
//! Split out of [`crate`]'s [`Interner`] impl so the crate root stays under
//! architectural rule R3's file line-count cap; these are [`Interner`] methods
//! like any other, just housed next to the field tables they serve.
//!
//! N1 allocates one [`FieldId`] per `record` / `trait` body field — and per
//! `newtype` named-tuple rep component — into the shared field arena and
//! records, per owner, the field-id list in source order (`record_fields` /
//! `trait_fields` / `newtype_reps`) plus the head names of the traits a type
//! `composes` (`composed_traits`). Only names + source links are stored
//! here; the field's *type* and the composed-trait *handle* are resolved
//! lazily at the type stage (see [`FieldData`]).

use crate::{FieldData, FieldId, Interner, Symbol, TraitId, TypeId, push};

impl Interner {
    /// Allocate a field handle (a `record` / `trait` / `state` field).
    ///
    /// # Panics
    /// Panics if the field id space is exhausted (more than `u32::MAX`).
    #[must_use]
    pub fn alloc_field(&mut self, data: FieldData) -> FieldId {
        FieldId(push(&mut self.fields, data))
    }

    /// The data behind a [`FieldId`].
    ///
    /// # Panics
    /// Panics if `id` was not produced by this interner.
    #[must_use]
    pub fn field_data(&self, id: FieldId) -> &FieldData {
        &self.fields[id.0 as usize]
    }

    /// Register a `record`'s body fields (in source order) under its [`TypeId`],
    /// once during N1 collection. The field-id **table** stays sparse — a
    /// fieldless record registers no field list — but the id is always recorded
    /// in the `record_types` set (see [`Self::is_record`]) so a fieldless record
    /// is still recognisable as a record, not mistaken for a `newtype` / alias.
    ///
    /// # Panics
    /// Panics if `id` already has record fields registered (a double walk).
    pub fn register_record_fields(&mut self, id: TypeId, fields: Vec<FieldId>) {
        self.record_types.insert(id);
        if fields.is_empty() {
            return;
        }
        let prev = self.record_fields.insert(id, fields);
        assert!(prev.is_none(), "ck_hir: record fields already for {id:?}");
    }

    /// The body fields of `id` (a `record`), in declaration order. Empty for a
    /// non-record, a fieldless record, or an uncollected type.
    #[must_use]
    pub fn record_fields(&self, id: TypeId) -> &[FieldId] {
        self.record_fields.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Whether `id` was declared as a `record` (via
    /// [`Self::register_record_fields`]), **including a fieldless record**.
    /// `false` for a `newtype`, a `type` alias, a `data` parent / variant, or
    /// any nominal that was allocated without a record-field registration.
    ///
    /// This is the distinguisher the arena-size calculation needs: an empty
    /// record legitimately sizes to `0` bytes, whereas an unrecognised (opaque)
    /// nominal must be reported unbounded rather than given a fabricated `0`.
    #[must_use]
    pub fn is_record(&self, id: TypeId) -> bool {
        self.record_types.contains(&id)
    }

    /// Register a `newtype`'s **named-tuple representation** components (in
    /// source order) under its [`TypeId`], once during N1 collection — the
    /// `(| position: usize, len: usize |)` of `newtype String<size: Size> =
    /// (| position: usize, len: usize |)`. Registers nothing for an empty list
    /// so the table stays sparse. The stored shape is **named** (one
    /// [`FieldId`] per labeled component — the §2a named tuple), never a
    /// positional `Tuple`; component *types* are lifted lazily at the type
    /// stage, exactly like record fields.
    ///
    /// # Panics
    /// Panics if `id` already has a rep registered (a double walk).
    pub fn register_newtype_rep(&mut self, id: TypeId, components: Vec<FieldId>) {
        if components.is_empty() {
            return;
        }
        let prev = self.newtype_reps.insert(id, components);
        assert!(prev.is_none(), "ck_hir: newtype rep already for {id:?}");
    }

    /// The named-tuple representation components of `id` (a `newtype`), in
    /// declaration order. Empty for a rep-less newtype or an uncollected type.
    #[must_use]
    pub fn newtype_rep(&self, id: TypeId) -> &[FieldId] {
        self.newtype_reps.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Register a `trait`'s body fields (in source order) under its [`TraitId`],
    /// once during N1 collection. Registers nothing for a method-only trait so
    /// the table stays sparse.
    ///
    /// # Panics
    /// Panics if `id` already has trait fields registered (a double walk).
    pub fn register_trait_fields(&mut self, id: TraitId, fields: Vec<FieldId>) {
        if fields.is_empty() {
            return;
        }
        let prev = self.trait_fields.insert(id, fields);
        assert!(prev.is_none(), "ck_hir: trait fields already for {id:?}");
    }

    /// The body fields of `id` (a `trait`), in declaration order. Empty for a
    /// method-only or uncollected trait.
    #[must_use]
    pub fn trait_fields(&self, id: TraitId) -> &[FieldId] {
        self.trait_fields.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Register the head names of the traits `id` `composes` (in source order),
    /// once during N1 collection. Registers nothing when the type composes
    /// nothing so the table stays sparse. `TY4c` resolves each name to a
    /// [`TraitId`] against module scope.
    ///
    /// # Panics
    /// Panics if `id` already has composed traits registered (a double walk).
    pub fn register_composed_traits(&mut self, id: TypeId, traits: Vec<Symbol>) {
        if traits.is_empty() {
            return;
        }
        let prev = self.composed_traits.insert(id, traits);
        assert!(prev.is_none(), "ck_hir: composed traits already for {id:?}");
    }

    /// The head names of the traits `id` `composes`, in source order. Empty
    /// when the type composes nothing or was not collected.
    #[must_use]
    pub fn composed_traits(&self, id: TypeId) -> &[Symbol] {
        self.composed_traits.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Register the head names of the other traits trait `id` `composes` (in
    /// source order), once during N1 collection. Registers nothing when the
    /// trait composes nothing so the table stays sparse. `TY4c` resolves each
    /// name to a [`TraitId`] against module scope and walks it transitively.
    ///
    /// # Panics
    /// Panics if `id` already has composed traits registered (a double walk).
    pub fn register_trait_composed_traits(&mut self, id: TraitId, traits: Vec<Symbol>) {
        if traits.is_empty() {
            return;
        }
        let prev = self.trait_composed_traits.insert(id, traits);
        assert!(
            prev.is_none(),
            "ck_hir: trait composed traits already for {id:?}",
        );
    }

    /// The head names of the other traits trait `id` `composes`, in source
    /// order. Empty when the trait composes nothing or was not collected.
    #[must_use]
    pub fn trait_composed_traits(&self, id: TraitId) -> &[Symbol] {
        self.trait_composed_traits
            .get(&id)
            .map_or(&[], Vec::as_slice)
    }
}
