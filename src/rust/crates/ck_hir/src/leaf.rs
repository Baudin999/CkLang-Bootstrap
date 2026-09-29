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
//! here, read by the checker (width / int-vs-float) and settled down to the
//! pass/codegen as a [`LeafReprs`] snapshot (the generic `(float, size)` →
//! Cranelift-type law).
//!
//! **The well-known spellings live in this file and nowhere else.** The
//! language ties a handful of literal forms to *named* declared leaves —
//! `true`/`false` to `Bool`, `'c'` to `Char`, a bare integer literal to the
//! default int (`i64`, what `Types.ck`'s `Int` aliases), a bare float literal
//! to `f64` — and those ties are resolution through the registry, expressed
//! once here. No other Rust crate spells a scalar name (the arch-test
//! `slice_primitives` gate); the CkLang-side re-expression of the literal ties
//! is the literals slice's (`LiteralDSL.ck`).

use std::collections::HashMap;

use crate::{Interner, Symbol, TraitId, TypeId};

/// The three machine facts a **scalar leaf** `newtype` (`Floor.ck`) carries in
/// its `{ size, signed, float }` attribute block — the whole of what the
/// compiler needs to lower it. `size` is the logical bit width; `signed` the
/// signed/unsigned opcode split + the literal range; `float` the int-vs-float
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

impl LeafRepr {
    /// The repr of the **default integer word** — `{ size: 64, signed: true,
    /// float: false }`, the shape of `i64` (what `Types.ck`'s `Int` aliases).
    /// The width-less tag for pass/driver-synthesized `i64` immediates
    /// (variant tags, frame offsets, watermarks) — a shape constant, no name.
    #[must_use]
    pub const fn word_int() -> Self {
        Self {
            size: 64,
            signed: true,
            float: false,
        }
    }

    /// The repr of the **default float word** — `{ size: 64, signed: false,
    /// float: true }`, the shape of `f64`. The float twin of
    /// [`Self::word_int`].
    #[must_use]
    pub const fn word_float() -> Self {
        Self {
            size: 64,
            signed: false,
            float: true,
        }
    }

    /// An unsigned integer word of `size` bits — the shape constructor for
    /// pass-synthesized sub-word immediates (a decoded `Char` code point is a
    /// 32-bit unsigned word, a truth word an 8-bit one). A shape, no name.
    #[must_use]
    pub const fn unsigned_word(size: u64) -> Self {
        Self {
            size,
            signed: false,
            float: false,
        }
    }

    /// Whether this repr is a full-word integer — a 64-bit int of either
    /// signedness (`i64` **or** `u64`/`usize`). The shape every "rides one
    /// `Int`/word machine word" driver decision keys on: at 64 bits a load /
    /// store / arithmetic op moves the same 8 bytes irrespective of signedness,
    /// so the scalar-width table is TOTAL over the 64-bit int class (not just
    /// the signed default). A shape test, never a name.
    #[must_use]
    pub const fn is_word_int(self) -> bool {
        !self.float && self.size == 64
    }

    /// The inclusive integer range this repr holds, or `None` for a float repr,
    /// which holds no integer by this law. A signed repr of `size` bits holds
    /// `-2^(size-1) ..= 2^(size-1) - 1`; an unsigned one holds `0 ..= 2^size - 1`,
    /// capped at the `i64` word the compiler folds in, so `u64` answers the
    /// non-negative half of the word.
    #[must_use]
    pub const fn int_range(self) -> Option<(i64, i64)> {
        if self.float {
            return None;
        }
        if self.size >= 64 {
            return Some(if self.signed {
                (i64::MIN, i64::MAX)
            } else {
                (0, i64::MAX)
            });
        }
        let span = 1i64 << self.size;
        Some(if self.signed {
            (-(span / 2), span / 2 - 1)
        } else {
            (0, span - 1)
        })
    }

    /// Whether a value the compiler KNOWS (a literal, a folded `const`, a
    /// folded expression over them) fits this repr exactly. The ONE fit law
    /// of Law 4 at compile time, owner ruling 2026-09-29: a known value that
    /// does not fit its target is refused, never truncated. The `const`
    /// admission (`ck_driver::compile::const_fold`) and the checker's two
    /// coercion spellings (`let x: u8 = 258`, `258::u8`, and element-wise for a
    /// list literal) all ask this one question.
    #[must_use]
    pub const fn holds_int(self, bits: i64) -> bool {
        match self.int_range() {
            Some((lo, hi)) => bits >= lo && bits <= hi,
            None => false,
        }
    }

    /// The repr's byte footprint in the static frame layout — the width half
    /// of the ONE generic `(float, size)` law: an int of ≤8 bits (incl. `bit`)
    /// is one byte, ≤16 two, ≤32 four, else eight; a float of ≤32 bits rides
    /// the 4-byte `f32` repr (`f8`/`f16` collapse to it, A4b), else eight.
    #[must_use]
    pub const fn byte_width(self) -> u32 {
        if self.float {
            if self.size <= 32 { 4 } else { 8 }
        } else {
            match self.size {
                0..=8 => 1,
                9..=16 => 2,
                17..=32 => 4,
                _ => 8,
            }
        }
    }
}

/// The settled **leaf-repr snapshot** — every declared scalar leaf's
/// [`TypeId`] → [`LeafRepr`], plus the well-known ids the pass itself
/// synthesizes types with (a lowered condition records `Bool`, a synthesized
/// tag the default int, a list length `usize`). Built once per compile from
/// the interner ([`Interner::settle_leaf_reprs`], the `slice_primitives.md` Step 3 settle
/// pass, modeled on the driver's `build_variant_tags`) and handed down —
/// `ck_lower` / `ck_codegen` read it and never consult a name.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct LeafReprs {
    reprs: HashMap<TypeId, LeafRepr>,
    bool_leaf: Option<TypeId>,
    default_int_leaf: Option<TypeId>,
    word_leaf: Option<TypeId>,
}

impl LeafReprs {
    /// The machine repr of `id`, if it is a declared scalar leaf.
    #[must_use]
    pub fn get(&self, id: TypeId) -> Option<LeafRepr> {
        self.reprs.get(&id).copied()
    }

    /// The declared `Bool` leaf's id, if the floor is loaded — the type the
    /// pass records on a synthesized condition / comparison result.
    #[must_use]
    pub const fn bool_leaf(&self) -> Option<TypeId> {
        self.bool_leaf
    }

    /// The declared default-int (`i64`) leaf's id, if the floor is loaded —
    /// the type the pass records on a synthesized tag / offset word.
    #[must_use]
    pub const fn default_int_leaf(&self) -> Option<TypeId> {
        self.default_int_leaf
    }

    /// The machine-word `usize` leaf's id, if the floor is loaded — the type
    /// the pass records on a synthesized length word (`List`'s `len`).
    #[must_use]
    pub const fn word_leaf(&self) -> Option<TypeId> {
        self.word_leaf
    }

    /// Register one leaf (test fixtures; production snapshots come whole from
    /// [`Interner::settle_leaf_reprs`]).
    pub fn insert(&mut self, id: TypeId, repr: LeafRepr) {
        self.reprs.insert(id, repr);
    }

    /// Pin the well-known `Bool` / default-int ids (test fixtures).
    pub fn set_well_known(&mut self, bool_leaf: Option<TypeId>, default_int_leaf: Option<TypeId>) {
        self.bool_leaf = bool_leaf;
        self.default_int_leaf = default_int_leaf;
    }

    /// Pin the well-known machine-word `usize` id (test fixtures).
    pub fn set_word_leaf(&mut self, word_leaf: Option<TypeId>) {
        self.word_leaf = word_leaf;
    }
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

    /// Register a **`newtype`-over-a-scalar**'s underlying machine repr under its
    /// OWN [`TypeId`], plus the `target` scalar leaf it reads/constructs at — a
    /// `newtype Address = usize` / `newtype Celsius = f64` / `newtype Money<c> =
    /// i64` reaches the machine as its scalar leaf (`plan_values_02.md` §4a), so
    /// the value-type layout law resolves it as one scalar word by the SAME
    /// [`Self::leaf_repr`] path a declared leaf uses. Unlike [`Self::register_leaf`]
    /// it adds **no** well-known-scalar name entry: the newtype is a distinct
    /// nominal, not a scalar *spelling* — only its machine footprint is shared.
    /// The `target` leaf id is stored so `v.value` on the newtype types as that
    /// scalar (the scalar-shape twin of the named-tuple rep — one rep-type law).
    pub fn register_newtype_scalar_repr(&mut self, id: TypeId, target: TypeId, repr: LeafRepr) {
        self.leaf_reprs.insert(id, repr);
        self.newtype_scalar_targets.insert(id, target);
    }

    /// The underlying scalar leaf a **scalar-rep** `newtype` `id` reads at — the
    /// [`TypeId`] `v.value` types as and `N(r)` constructs from (`newtype Money<c>
    /// = i64` → `i64`'s id). `None` for a named-tuple-rep newtype (its rep is the
    /// [`Self::newtype_rep`] components), a record, a `data`, or a machine leaf.
    /// The scalar-shape half of the one rep-type law.
    #[must_use]
    pub fn newtype_scalar_target(&self, id: TypeId) -> Option<TypeId> {
        self.newtype_scalar_targets.get(&id).copied()
    }

    /// Register a **transparent scalar alias** (`type Int = i64`, `type usize
    /// = u64`): the alias spelling resolves to the *target leaf's* [`TypeId`],
    /// so `Int` and `i64` are the same type everywhere — the one generic
    /// alias-transparency law (`ck_resolve::alloc_item`). The alias adds no
    /// repr (the leaf already has one).
    pub fn register_well_known_alias(&mut self, name: Symbol, target: TypeId) {
        self.well_known_scalars.insert(name, target);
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

    /// Bind the well-known `String` `newtype` id (resolve, from the declared
    /// name `"String"` — the sanctioned name→id binding). Called once when the
    /// roster's `newtype String<size>` is collected.
    pub fn register_string_id(&mut self, id: TypeId) {
        self.string_id = Some(id);
    }

    /// Bind the well-known `EmptyString` `newtype` id (resolve, from the declared
    /// name `"EmptyString"`). Called once when the roster's
    /// `newtype EmptyString = (| position, len |)` is collected.
    pub fn register_empty_string_id(&mut self, id: TypeId) {
        self.empty_string_id = Some(id);
    }

    /// Bind the well-known `List` `newtype` id (resolve, from the declared name
    /// `"List"` — the same sanctioned name→id binding as `String`). Called once
    /// when the roster's `newtype List<T, size>` is collected.
    pub fn register_list_id(&mut self, id: TypeId) {
        self.list_id = Some(id);
    }

    /// The declared `String` `newtype`'s [`TypeId`], if the roster is loaded.
    #[must_use]
    pub const fn string_id(&self) -> Option<TypeId> {
        self.string_id
    }

    /// The declared `List` `newtype`'s [`TypeId`], if the roster is loaded.
    #[must_use]
    pub const fn list_id(&self) -> Option<TypeId> {
        self.list_id
    }

    /// The declared `EmptyString` `newtype`'s [`TypeId`], if the roster is loaded.
    #[must_use]
    pub const fn empty_string_id(&self) -> Option<TypeId> {
        self.empty_string_id
    }

    /// Register a declared top-level type's bare `name` → its canonical `id` in
    /// the project-global nominal roster. First-declaration-wins: a name already
    /// bound (the floor's, loaded first) is not overwritten, so the referencing
    /// side always agrees with the earliest declaration. Called once per type
    /// declaration at N1 collection.
    pub fn register_nominal_id(&mut self, name: Symbol, id: TypeId) {
        self.nominal_ids.entry(name).or_insert(id);
    }

    /// The canonical [`TypeId`] a declared top-level type's bare `name` resolves
    /// to across the whole closure, if any unit declared it. The type lift's
    /// cross-unit fallback, consulted only after the referencing module's own
    /// scope misses — the general form of [`Self::string_id`].
    #[must_use]
    pub fn nominal_id(&self, name: Symbol) -> Option<TypeId> {
        self.nominal_ids.get(&name).copied()
    }

    /// Register a declared `trait`'s bare `name` → its [`TraitId`] in the
    /// project-global trait roster. First-declaration-wins, like
    /// [`Self::register_nominal_id`]. Called once per `trait` declaration at N1.
    pub fn register_trait_id(&mut self, name: Symbol, id: TraitId) {
        self.trait_ids.entry(name).or_insert(id);
    }

    /// Whether **any** unit in the closure declares a `trait` named `name` — the
    /// existence probe the composes-names-a-trait check (E0750) consults so a
    /// cross-module-real trait (`Types.ck`'s `composes Equals`, `Equals` in
    /// `Prelude.ck`) is not mistaken for a missing one. Existence only; it never
    /// governs which `TraitId` an `impl` / auto-derive binds (that stays the
    /// per-module `scope.lookup`).
    #[must_use]
    pub fn trait_name_declared(&self, name: Symbol) -> bool {
        self.trait_ids.contains_key(&name)
    }

    /// The canonical [`TraitId`] a `trait` `name` binds across the whole closure,
    /// if any unit declares it — the **binding sibling** of
    /// [`Self::trait_name_declared`]. The cross-module fallback the trait-reference
    /// resolver consults after a per-module `scope.lookup` miss, so an `impl` head
    /// (or a `composes` clause) written where its trait lives in **another** unit
    /// binds the one project-global id (an app module's `impl Add<Money<USD>, …>`
    /// over the Prelude's `Add`). The general form of [`Self::nominal_id`] for
    /// traits; sound because trait names are project-globally unique (no shadowing,
    /// first-declaration-wins), so there is exactly one id to bind.
    #[must_use]
    pub fn trait_id(&self, name: Symbol) -> Option<TraitId> {
        self.trait_ids.get(&name).copied()
    }

    /// The declared `Bool` leaf — the type of a `true`/`false` literal and of
    /// a condition. A literal-form tie (module docs), resolved through the
    /// registry; `None` until the floor unit is loaded.
    #[must_use]
    pub fn bool_leaf(&self) -> Option<TypeId> {
        self.symbol("Bool").and_then(|s| self.well_known_scalar(s))
    }

    /// The declared `Char` leaf — the type of a `'c'` literal (literal-form
    /// tie, module docs). `None` until the floor unit is loaded.
    #[must_use]
    pub fn char_leaf(&self) -> Option<TypeId> {
        self.symbol("Char").and_then(|s| self.well_known_scalar(s))
    }

    /// The **default integer** leaf — what a bare integer literal synthesizes
    /// to, and what `Types.ck`'s `type Int = i64` aliases (literal-form tie,
    /// module docs). `None` until the floor unit is loaded.
    #[must_use]
    pub fn default_int_leaf(&self) -> Option<TypeId> {
        self.symbol("i64").and_then(|s| self.well_known_scalar(s))
    }

    /// The **default float** leaf — what a bare float literal synthesizes to
    /// (`f64`; literal-form tie, module docs). `None` until the floor unit is
    /// loaded.
    #[must_use]
    pub fn default_float_leaf(&self) -> Option<TypeId> {
        self.symbol("f64").and_then(|s| self.well_known_scalar(s))
    }

    /// The **machine word** leaf — the type `Floor.ckh`'s `type usize = u64`
    /// aliases, reached through the same alias-transparency law every other
    /// well-known spelling uses. This is `plan_sizes.md` decision B — "`WORD`
    /// is derived, never declared in Rust: the machine word **is**
    /// `sizeof::<usize>()`" — expressed as a lookup: Rust holds no width, it
    /// asks the floor's own declaration. It is the type `Prelude::sizeof`
    /// returns and therefore the type a type's `.size` / `.bits` attribute
    /// answers in (`plan_sizes.md` §1.1: `fn sizeof<T>() -> usize = T.size`).
    /// `None` until the floor unit is loaded.
    #[must_use]
    pub fn word_leaf(&self) -> Option<TypeId> {
        self.symbol("usize").and_then(|s| self.well_known_scalar(s))
    }

    /// The `slice_primitives.md` **Step 3 settle pass**: snapshot every
    /// declared leaf's repr (plus the well-known `Bool` / default-int / word
    /// ids the pass synthesizes types with) into a [`LeafReprs`] handed down to
    /// `ck_lower` / `ck_codegen`. Mirrors the driver's `build_variant_tags`:
    /// settle once, read everywhere, re-derive nothing.
    #[must_use]
    pub fn settle_leaf_reprs(&self) -> LeafReprs {
        LeafReprs {
            reprs: self.leaf_reprs.clone(),
            bool_leaf: self.bool_leaf(),
            default_int_leaf: self.default_int_leaf(),
            word_leaf: self.word_leaf(),
        }
    }
}

#[cfg(test)]
mod fit_tests {
    use super::LeafRepr;

    const fn int(size: u64, signed: bool) -> LeafRepr {
        LeafRepr {
            size,
            signed,
            float: false,
        }
    }

    /// The edges of each class, both sides: the last value in, the first out.
    #[test]
    fn a_known_value_fits_exactly_its_repr_range() {
        let u8 = int(8, false);
        assert!(u8.holds_int(0) && u8.holds_int(255));
        assert!(!u8.holds_int(256) && !u8.holds_int(-1));
        let i8 = int(8, true);
        assert!(i8.holds_int(-128) && i8.holds_int(127));
        assert!(!i8.holds_int(128) && !i8.holds_int(-129));
        let bit = int(1, false);
        assert!(bit.holds_int(1) && !bit.holds_int(2));
        let u64 = int(64, false);
        assert!(u64.holds_int(i64::MAX) && !u64.holds_int(-1));
        assert!(int(64, true).holds_int(i64::MIN));
    }

    /// A float repr holds no integer by this law: int into float is a
    /// cross-class conversion, never a fit question.
    #[test]
    fn a_float_repr_holds_no_integer() {
        assert_eq!(LeafRepr::word_float().int_range(), None);
        assert!(!LeafRepr::word_float().holds_int(0));
    }
}
