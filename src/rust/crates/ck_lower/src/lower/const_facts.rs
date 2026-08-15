//! The driver-settled **module-const fact table** (the `VariantFacts`
//! pattern): each foldable `const`'s [`ConstId`] → its compile-time
//! [`ConstVal`].
//!
//! Law 1: a module `const` is a number the compiler computes from source, so
//! a reference to one lowers to exactly the immediate its literal would — no
//! storage, no load, zero footprint. The driver folds every initializer it
//! can (literals, references to other consts, parenthesized integer
//! arithmetic) before lowering begins (`ck_driver::compile::const_fold`); a
//! reference to a const absent from this table is the honest spanned
//! [`super::LowerError::ConstUnfoldable`], never a guess.

use std::collections::HashMap;

use ck_hir::ConstId;

use crate::floor_ir::ConstVal;

/// The settled `ConstId → ConstVal` table. Absence means "the driver could
/// not fold this initializer" — the lowering refuses the reference with a
/// spanned error; it never invents a value.
#[derive(Clone, Debug, Default)]
pub struct ConstFacts {
    map: HashMap<ConstId, ConstVal>,
}

impl ConstFacts {
    /// Record one folded const.
    pub fn insert(&mut self, id: ConstId, value: ConstVal) {
        self.map.insert(id, value);
    }

    /// The folded value of `id`, if its initializer folded.
    #[must_use]
    pub fn get(&self, id: ConstId) -> Option<&ConstVal> {
        self.map.get(&id)
    }
}
