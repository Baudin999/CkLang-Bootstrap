//! The **project size table** — one priced row per type the project declares.
//!
//! The owner's ruling (2026-08-18): *"I want our coherence table to carry the
//! sizes of the types themselves … every `let`, every function, every `const`,
//! every lambda carries its size and a reference to the coherence table."* This
//! is the row store that ruling needs. It is minted here, beside the one size
//! walk, for one reason: **a size table that is not the size walk's own memo is
//! a second answer**, and this module's parent already records what the last
//! second answer cost (`super`'s header — the retired `LIST_HANDLE_BYTES`
//! constant that under-counted every `List` by a word, everywhere, for as long
//! as it existed).
//!
//! So the contract is exactly one line long:
//!
//! ```text
//! rows.entry(ty).or_insert_with(|| type_size(&ty, layout))
//! ```
//!
//! Nothing here walks a type. Nothing here knows a byte width. A row is
//! [`super::type_size`]'s answer, cached under the type that asked for it, and
//! the *only* way a row can differ from a fresh `type_size` call is if
//! `type_size` itself stopped being a function of `(ty, layout)`.
//!
//! # Why the key is `Ty` and never `TypeId`
//!
//! `String<64>` is not `String<128>`; `List<Int, 12>` is not `List<Int, 13>`
//! (`crate::ty` — value arguments are invariant, "identity is by value"). Both
//! spellings share one [`TypeId`](ck_hir::TypeId). A `TypeId`-keyed size table
//! would therefore hold ONE row for two types of different widths and hand the
//! wrong number to whichever asked second — the owner's ruling 1 defect reborn
//! as a cache. [`Ty`] carries the arguments, derives `Ord`, and is the only key
//! that can tell the two apart.
//!
//! # Why the store is a `BTreeMap`
//!
//! Determinism is a correctness property here, not tidiness.
//! `ProjectCoherenceTable::traits_for` records the measurement: a `HashMap` key
//! sweep runs in `RandomState` order — a *different* order in every process —
//! and one unsorted sweep made a single unchanged source directory compile to
//! two different binaries, emitting 0 diagnostics in 11 of 20 runs and 5 in the
//! other 9. A `BTreeMap` sweeps in `Ty`'s canonical order, which is the same
//! order in every process, on every machine.

use std::collections::BTreeMap;

use crate::Ty;

use super::{TypeLayout, TypeSize, type_size};

/// Every type the project declares, priced once.
///
/// A pure memo over [`super::type_size`]: see the module header for why that
/// is the whole of the contract, why the key is [`Ty`], and why the store is
/// ordered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectSizeTable {
    /// One row per distinct declared type, in `Ty`'s canonical order.
    rows: BTreeMap<Ty, TypeSize>,
}

impl ProjectSizeTable {
    /// A fresh, empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The row for `ty`, pricing it through [`super::type_size`] on first ask
    /// and returning the cached answer on every later one.
    ///
    /// This is the **only** way a row enters the table. There is no second
    /// insert, no override, and no "known width" shortcut — the one size walk
    /// is the one answer.
    pub fn price(&mut self, ty: &Ty, layout: &impl TypeLayout) -> &TypeSize {
        self.rows
            .entry(ty.clone())
            .or_insert_with(|| type_size(ty, layout))
    }

    /// The priced row for `ty`, or `None` when this project never declared it.
    ///
    /// Absence is honest: it means no declaration named this type, not that the
    /// type is zero-sized. A caller that needs a size for an undeclared type
    /// prices it with [`Self::price`].
    #[must_use]
    pub fn get(&self, ty: &Ty) -> Option<&TypeSize> {
        self.rows.get(ty)
    }

    /// Every `(type, size)` row, in `Ty`'s canonical order.
    pub fn rows(&self) -> impl Iterator<Item = (&Ty, &TypeSize)> {
        self.rows.iter()
    }

    /// How many distinct types carry a row.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the table holds no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena_size::tests::FakeLayout;
    use ck_hir::{Symbol, TypeId};

    /// A row is `type_size`'s answer and nothing else — asserted against a
    /// fresh call, for both a bounded and an unbounded type.
    #[test]
    fn a_row_is_exactly_what_type_size_answers() {
        let layout = FakeLayout::new();
        let mut table = ProjectSizeTable::new();
        for ty in [Ty::Unknown, Ty::Nothing, Ty::Var(crate::TypeVarId(0))] {
            let direct = type_size(&ty, &layout);
            assert_eq!(*table.price(&ty, &layout), direct, "row differs for {ty:?}");
        }
    }

    /// The memo answers the SAME row on the second ask — a `price` call is a
    /// lookup, never a second walk.
    #[test]
    fn pricing_twice_returns_one_row() {
        let layout = FakeLayout::new();
        let mut table = ProjectSizeTable::new();
        let ty = Ty::Unknown;
        let first = table.price(&ty, &layout).clone();
        let second = table.price(&ty, &layout).clone();
        assert_eq!(first, second);
        assert_eq!(table.len(), 1, "one type, one row");
    }

    /// The ruling-1 defect, as a cell: two `String<N>` spellings that share one
    /// `TypeId` must hold two rows. A `TypeId`-keyed table collapses them.
    #[test]
    fn two_value_arguments_are_two_rows() {
        let layout = FakeLayout::new();
        let mut table = ProjectSizeTable::new();
        let sized = |n: u64| Ty::Nominal {
            id: TypeId(0),
            args: vec![Ty::Value {
                name: Symbol(0),
                ty: Box::new(Ty::Unknown),
                value: crate::ConstValue::Int(n),
            }],
        };
        table.price(&sized(64), &layout);
        table.price(&sized(128), &layout);
        assert_eq!(table.len(), 2, "String<64> is not String<128>");
    }
}
