//! The **module-`const` value registry** of [`Interner`] — the one place a
//! `const`'s compile-time scalar lives, and the reason a size may be SPELLED by
//! the `const` that computes it.
//!
//! Split out of [`crate`]'s [`Interner`] impl so the crate root stays under
//! architectural rule R3's file line-count cap; these are [`Interner`] methods
//! like any other, housed next to the table they serve (`const_values`).
//!
//! **Who writes it:** exactly one pass — `ck_resolve::link_project`'s
//! module-const fold, over the whole linked closure, before any stage that
//! could read a const. There is no second evaluator: the driver's `ConstFacts`
//! (the codegen immediates) reads this table too and only *admits* each value
//! against its declared ascription.
//!
//! **Who reads it:**
//!
//! - the type lift, for a **value slot** filled by a const name
//!   (`List<byte, WINDOW>` — `ck_types::lift::lift_generic_args`);
//! - body lowering, for a **`while<…>` iteration bound** spelled as a const
//!   name (`ck_resolve::lower::loops_lower`);
//! - the driver's const fold, for the immediate a const REFERENCE lowers to.
//!
//! Law 1 is what makes the table necessary: *every size, offset, capacity and
//! location is a number the compiler computes from source*. A language whose
//! whole claim is that cannot be one where a size may not be spelled by the
//! `const` that derives it — a bound written twice (once as the `const` that
//! documents the derivation, once as the literal the checker will take) is two
//! places holding one number, which is the thing this language exists to
//! abolish.

use crate::{ConstId, Interner, Symbol};

/// A module `const`'s folded compile-time value — the closed frame the fold
/// admits. Anything wider (a record, a list) never lands in the table, and a
/// reader treats absence as "not a compile-time value", never as a guess. A
/// const record's FIELDS do land, one scalar each ([`Interner::const_field`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ConstScalar {
    /// An integer value, at word width. The declared repr is NOT applied here —
    /// admitting the value against its ascription (Law 4, both directions) is
    /// the reader's, and the driver's `DeclaredShape::admit` is where it
    /// happens for the codegen immediate.
    Int(i64),
    /// A boolean value.
    Bool(bool),
    /// A `String` value: the literal's **decoded** bytes, escapes already
    /// processed by [`crate::decode_str_literal`] — the one escape table the
    /// lexer, the checker's measure and body lowering all read. Not a number,
    /// and deliberately in this table anyway: `project.ck`'s
    /// `const name: String = "…"` is the manifest every CkLang project carries,
    /// so a `String` const is the most common const the language has. Its
    /// immediate is the same two words of rodata a `String` literal lowers to
    /// (`ck_lower::floor_ir::ConstVal::Str`), which is why it can ride the same
    /// registry as a scalar without a second evaluator.
    Str(Box<str>),
}

impl Interner {
    /// Record `id`'s folded compile-time value. Called once per `const`
    /// DECLARATION, so a module whose header and impl both spell the same
    /// `const` writes twice — last spelling wins, which is the acceptance
    /// `tests/capability/header_and_impl_const_may_disagree_silently.cktest`
    /// pins until the header contract is enforced.
    pub fn register_const_value(&mut self, id: ConstId, value: ConstScalar) {
        self.const_values.insert(id, value);
    }

    /// `id`'s folded compile-time value, or `None` when the initializer was
    /// outside the foldable frame (a cycle, an overflow, a division by zero,
    /// or any non-scalar form).
    #[must_use]
    pub fn const_value(&self, id: ConstId) -> Option<ConstScalar> {
        self.const_values.get(&id).cloned()
    }

    /// `id`'s folded value as an integer — the size-position reader. `None` for
    /// an unfoldable const AND for a `Bool` or `String` one: neither names a
    /// size.
    #[must_use]
    pub fn const_int(&self, id: ConstId) -> Option<i64> {
        match self.const_value(id)? {
            ConstScalar::Int(bits) => Some(bits),
            ConstScalar::Bool(_) | ConstScalar::Str(_) => None,
        }
    }

    /// Record that the field `field` of the record `const` `id` folds to
    /// `value` — a field of a const record whose initializer folds is a known
    /// value, one rule for the checker, a size slot and a const initializer.
    pub fn register_const_field(&mut self, id: ConstId, field: Symbol, value: ConstScalar) {
        self.const_fields.insert((id, field), value);
    }

    /// The folded value of `id.field`, or `None` when `id` is not a record
    /// const or that field's initializer did not fold.
    #[must_use]
    pub fn const_field(&self, id: ConstId, field: Symbol) -> Option<ConstScalar> {
        self.const_fields.get(&(id, field)).cloned()
    }

    /// `id.field` as an integer — the size-position reader of a const record's
    /// field. `None` for a `Bool` or `String` field, as [`Self::const_int`].
    #[must_use]
    pub fn const_field_int(&self, id: ConstId, field: Symbol) -> Option<i64> {
        match self.const_field(id, field)? {
            ConstScalar::Int(bits) => Some(bits),
            ConstScalar::Bool(_) | ConstScalar::Str(_) => None,
        }
    }

    /// Register `Module::name` → `id`, first declaration wins.
    pub fn register_qualified_const(&mut self, qualified: Symbol, id: ConstId) {
        self.qualified_consts.entry(qualified).or_insert(id);
    }

    /// The const a module-qualified name (`Project::measured`) names.
    #[must_use]
    pub fn qualified_const(&self, qualified: Symbol) -> Option<ConstId> {
        self.qualified_consts.get(&qualified).copied()
    }
}
