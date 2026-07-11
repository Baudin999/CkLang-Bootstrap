//! Scalar-leaf machine repr + the well-known-scalar registry.
//!
//! Split out of [`crate`]'s [`Interner`] impl so the crate root stays under
//! architectural rule R3's file line-count cap; these are [`Interner`] methods
//! like any other, just housed next to the [`LeafRepr`] they serve.
//!
//! A **scalar leaf** is a `Floor.ck` `newtype` carrying a `{ size, signed,
//! float }` attribute block — the whole of what the compiler needs to lower it
//! (`slice_primitives.md` Step 3). The repr is the type-level sibling of the
//! variant tables: a scalar is an opaque `Ty::Nominal` whose machine facts live
//! here, read by the checker (width / int-vs-float) and copied down to codegen
//! as the `LeafReprMap` (the generic `(float, size)` → Cranelift-type law).

use crate::{Interner, Symbol, TypeId};

/// The three machine facts a **scalar leaf** `newtype` (`Floor.ck`) carries in
/// its `{ size, signed, float }` attribute block — the whole of what the
/// compiler needs to lower it. `size` is the logical bit width; `signed` the
/// signed/unsigned opcode split + literal range; `float` the int-vs-float
/// Cranelift family. Codegen derives the Cranelift type by ONE generic function
/// of these fields, never by name (`slice_primitives.md` Step 3). Populated by
/// resolve when a leaf declaration is collected ([`Interner::register_leaf`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LeafRepr {
    /// The logical bit width (`8` for `i8`, `1` for `bit`).
    pub size: u64,
    /// The signed/unsigned split — `true` for `i8`…`i64`, `false` otherwise.
    pub signed: bool,
    /// The int-vs-float family — `true` for `f8`…`f64`, `false` otherwise.
    pub float: bool,
}

impl Interner {
    /// Register a **scalar leaf** `newtype` (`Floor.ck`): its machine repr, keyed
    /// by the leaf's [`TypeId`], and its bare spelling in the well-known-scalar
    /// registry. Called by resolve when a `{ size, signed, float }` leaf
    /// declaration is collected. The name lets a scalar reference resolve without
    /// a module import; the repr is read by the checker and copied to codegen.
    pub fn register_leaf(&mut self, id: TypeId, name: Symbol, repr: LeafRepr) {
        self.leaf_reprs.insert(id, repr);
        self.well_known_scalars.insert(name, id);
    }

    /// The machine repr of the scalar leaf `id`, if `id` names a registered leaf.
    /// A `None` means `id` is not a scalar leaf (a record, a `data` type, an
    /// ordinary `newtype`).
    #[must_use]
    pub fn leaf_repr(&self, id: TypeId) -> Option<LeafRepr> {
        self.leaf_reprs.get(&id).copied()
    }

    /// Whether `id` is a registered scalar leaf.
    #[must_use]
    pub fn is_leaf(&self, id: TypeId) -> bool {
        self.leaf_reprs.contains_key(&id)
    }

    /// The [`TypeId`] a scalar leaf's bare spelling (`name`) resolves to, if it
    /// is a registered well-known scalar. The type lift consults this before a
    /// module-scope lookup so a scalar is always in scope.
    #[must_use]
    pub fn well_known_scalar(&self, name: Symbol) -> Option<TypeId> {
        self.well_known_scalars.get(&name).copied()
    }

    /// Every registered scalar leaf's [`TypeId`] paired with its [`LeafRepr`] —
    /// the driver folds this into codegen's `LeafReprMap` (the generic
    /// `(float, size)` → Cranelift-type law), mirroring [`Self::variant_tags`].
    pub fn leaf_reprs(&self) -> impl Iterator<Item = (TypeId, LeafRepr)> + '_ {
        self.leaf_reprs.iter().map(|(&id, &repr)| (id, repr))
    }
}
