//! The **same-name-by-arity default** side-table methods of [`Interner`]
//! (the root `Types.ck` locked rule, owner 2026-07-11).
//!
//! Split out of [`crate`]'s [`Interner`] impl so the crate root stays under
//! architectural rule R3's file line-count cap; these are [`Interner`]
//! methods like any other, housed next to the table they serve
//! (`arity_defaults`). Populated by the resolver when it pairs a `type N =
//! N<literal-args>` alias with the parameterized declaration of `N`; read by
//! the type lift so a bare `N` resolves to `N<literal-args>` — the SAME
//! `TypeId` + args as the explicit spelling (alias transparency). Generic:
//! keyed by `TypeId`, never by a type's name.

use crate::{Interner, TypeId};

impl Interner {
    /// Register the same-name-by-arity default arguments of `id` — the
    /// literal arguments of the `type N = N<literal-args>` alias paired with
    /// the parameterized declaration of `N`. Once per pair; the resolver
    /// judges a second same-name alias a duplicate before calling this.
    ///
    /// # Panics
    /// Panics if `id` already has a default registered (a resolver bug).
    pub fn register_arity_default(&mut self, id: TypeId, args: Vec<u64>) {
        let prev = self.arity_defaults.insert(id, args);
        assert!(prev.is_none(), "ck_hir: arity default already for {id:?}");
    }

    /// The same-name-by-arity default arguments of `id`, if a paired
    /// `type N = N<literal-args>` alias registered them. `None` for a type
    /// with no such alias — a bare parameterized head then keeps its
    /// argument-less nominal (the pre-existing fail-soft).
    #[must_use]
    pub fn arity_default(&self, id: TypeId) -> Option<&[u64]> {
        self.arity_defaults.get(&id).map(Vec::as_slice)
    }
}
