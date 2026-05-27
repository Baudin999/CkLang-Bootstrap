#![forbid(unsafe_code)]

//! The type checker. This crate lifts name-resolved HIR handles into a `Ty`
//! the checker can compare and instantiate, assigns a type to every
//! expression, and checks every assignment / argument / return.
//!
//! **Slice TY1** (this file) lands the foundation every later slice calls:
//!
//! - the [`Ty`] representation — primitives, the [`String`](Ty::String) /
//!   [`EmptyString`](Ty::EmptyString) split, nominal records, normalized
//!   unions, type variables, function types, [`Nothing`](Ty::Nothing), and
//!   [`Unit`](Ty::Unit);
//! - **union normalization** ([`Ty::union`]) — flatten, dedupe, order-insensitive,
//!   singleton-collapse, `Nothing`-absorb, so two spellings of one union compare
//!   equal in a single step;
//! - the **assignability relation** ([`assignable`]) — the whole of CkLang's
//!   "subtyping," a disjunction of exactly four cases. There is no lattice, no
//!   variance, no width or depth subtyping.
//!
//! Design: `docs/impl/type-system/type-representation.md` (the keystone) and the
//! TY1 spec `docs/impl/type-system/TY1-type-ir-and-assignability.md`.
//!
//! TY1 emits **no diagnostic**: assignability is a pure judgment that TY2's
//! bidirectional checker consults when it walks an expression. The first fired
//! `E07xx` (an argument-type mismatch) lands with TY2.

use ck_hir::TypeId;

/// A generic type parameter awaiting instantiation — the `T` in `List<T>`
/// before it is pinned to a concrete type. Allocated by the checker (not the
/// resolver), local to one generic scope; the inner `u32` is its dense index.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TypeVarId(pub u32);

/// A built-in scalar type.
///
/// `Int` is the default integer: a literal with no contextual type infers
/// `Int`. The concrete integer-width set (`I32` / `I64` / `U16` / …) is
/// **provisional** — pending the stdlib pass
/// (`docs/stdlib/type_primitives.md`) — and is modelled here only as far as the
/// assignability rules need it: distinct widths are distinct types with **no
/// coercion** between them (`I32` is not assignable to `I64`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Primitive {
    /// The default integer; its concrete width pins later.
    Int,
    /// Provisional fixed-width integers (the stdlib pass settles the full set).
    I32,
    I64,
    U16,
    Bool,
    Char,
    F64,
}

/// A type, as the checker reasons about it.
///
/// `Ty` derives a total order (`PartialOrd`/`Ord`). That order is a **canonical
/// sort key** — it gives [`Ty::union`] a deterministic member ordering so two
/// spellings of one union are bitwise-equal — and is never a semantic ranking
/// of types.
///
/// The [`Union`](Ty::Union) variant is held normalized; build one through
/// [`Ty::union`] rather than constructing the variant directly, so the
/// normalization invariants hold at every use site.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Ty {
    /// A built-in scalar.
    Primitive(Primitive),
    /// A non-empty string. Structurally guaranteed to hold at least one
    /// character (`docs/types.md` — the `String` / `EmptyString` split).
    String,
    /// The empty string — a type with the single inhabitant `""`.
    EmptyString,
    /// A nominal record or a lowered `data` variant: a [`TypeId`] plus its type
    /// arguments. Type arguments are **invariant**: `List<Cat>` and
    /// `List<Animal>` are unrelated types.
    Nominal {
        /// The declaration this type names.
        id: TypeId,
        /// The type arguments, in declaration order (empty for a non-generic
        /// type or a payload-free variant).
        args: Vec<Ty>,
    },
    /// A normalized union (`or`) — a set of two or more member types. Always
    /// produced by [`Ty::union`]; a one-member or empty union never reaches
    /// this variant (it collapses to the member, or to [`Nothing`](Ty::Nothing)).
    Union(Vec<Ty>),
    /// A generic parameter awaiting instantiation.
    Var(TypeVarId),
    /// A function type — the type of a lambda or a function reference.
    Fn {
        /// Parameter types, in order.
        params: Vec<Ty>,
        /// The return type.
        ret: Box<Ty>,
    },
    /// The uninhabited bottom type: a value that can never exist, usable where
    /// any type is expected (`docs/types.md` — the `Nothing` type).
    Nothing,
    /// The one-value type.
    Unit,
}

impl Ty {
    /// Build a **normalized** union from `members`.
    ///
    /// Applies, in order: flatten nested unions, absorb `Nothing` (it adds no
    /// inhabitant), deduplicate, sort by the canonical key, then collapse — a
    /// one-member union *is* that member, and an empty union (every member was
    /// `Nothing`) is [`Nothing`](Ty::Nothing). The result is therefore never a
    /// single-member [`Union`](Ty::Union).
    #[must_use]
    pub fn union(members: impl IntoIterator<Item = Ty>) -> Ty {
        let mut leaves = Vec::new();
        for m in members {
            flatten_into(m, &mut leaves);
        }
        leaves.sort();
        leaves.dedup();
        match leaves.len() {
            0 => Ty::Nothing,
            1 => leaves.swap_remove(0),
            _ => Ty::Union(leaves),
        }
    }
}

/// Push the normalized leaves of `ty` onto `out`: a union dissolves into its
/// members (recursively, so a directly-built nested union still flattens) and a
/// `Nothing` is dropped; every other type is a leaf.
fn flatten_into(ty: Ty, out: &mut Vec<Ty>) {
    match ty {
        Ty::Union(members) => {
            for m in members {
                flatten_into(m, out);
            }
        }
        Ty::Nothing => {}
        leaf => out.push(leaf),
    }
}

/// May a value of type `from` be used where `to` is expected?
///
/// This is the *whole* of CkLang's assignability — there is no general
/// subtyping. It is the disjunction of exactly four cases
/// (`docs/impl/type-system/type-representation.md`):
///
/// 1. **Identity** — `from` and `to` are the same `Ty` (same nominal `TypeId`
///    with **identical** type arguments; invariant).
/// 2. **Tag membership into a union** — `to` is a union and `from` is a member,
///    or a sub-union all of whose members are members of `to`.
/// 3. **`Nothing` into anything** — a value that can never exist is vacuously
///    usable anywhere.
/// 4. **The `String` / `EmptyString` split** — case 2 specialized to the
///    built-in text union `String or EmptyString`; it needs no extra code,
///    since `String` and `EmptyString` are ordinary members of that union.
///
/// Everything outside these is **not** assignable (a future `E07xx`): no width
/// subtyping, no variance, no numeric coercion.
#[must_use]
pub fn assignable(from: &Ty, to: &Ty) -> bool {
    // Case 1: identity (type arguments must match exactly — invariance).
    if from == to {
        return true;
    }
    // Case 3: `Nothing` flows into anything.
    if matches!(from, Ty::Nothing) {
        return true;
    }
    // Cases 2 & 4: tag (or sub-union) membership into a union. Members are
    // normalized leaves, so set membership is plain equality.
    if let Ty::Union(members) = to {
        return match from {
            Ty::Union(from_members) => from_members.iter().all(|m| members.contains(m)),
            single => members.contains(single),
        };
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- construction helpers ------------------------------------------------

    fn nominal(id: u32, args: Vec<Ty>) -> Ty {
        Ty::Nominal {
            id: TypeId(id),
            args,
        }
    }

    /// Three distinct nominal records and a unit-less `data`-style tag set,
    /// reused across the assignability tests.
    fn cat() -> Ty {
        nominal(1, vec![])
    }
    fn dog() -> Ty {
        nominal(2, vec![])
    }
    fn fish() -> Ty {
        nominal(3, vec![])
    }
    /// `Maybe::Some<arg>` — a generic, payload-carrying variant.
    fn some(arg: Ty) -> Ty {
        nominal(10, vec![arg])
    }
    /// `Maybe::None` — payload-free, so non-generic and shared by every `Maybe<_>`.
    fn none() -> Ty {
        nominal(11, vec![])
    }
    /// `Maybe<arg>` lowers to `Some<arg> or None`.
    fn maybe(arg: Ty) -> Ty {
        Ty::union([some(arg), none()])
    }
    fn list(arg: Ty) -> Ty {
        nominal(20, vec![arg])
    }
    fn int() -> Ty {
        Ty::Primitive(Primitive::Int)
    }

    // ---- union normalization -------------------------------------------------

    #[test]
    fn union_flattens_nested() {
        // (Cat or Dog) or Fish  ≡  Cat or Dog or Fish
        let nested = Ty::union([Ty::union([cat(), dog()]), fish()]);
        let flat = Ty::union([cat(), dog(), fish()]);
        assert_eq!(nested, flat);
        let Ty::Union(members) = &nested else {
            panic!("expected a union of three members");
        };
        assert_eq!(members.len(), 3, "no nested Union should survive");
    }

    #[test]
    fn union_dedupes() {
        assert_eq!(Ty::union([cat(), cat()]), cat());
        assert_eq!(Ty::union([cat(), dog(), cat()]), Ty::union([cat(), dog()]));
    }

    #[test]
    fn union_is_order_insensitive() {
        assert_eq!(Ty::union([cat(), dog()]), Ty::union([dog(), cat()]));
        assert_eq!(
            Ty::union([Ty::String, Ty::EmptyString]),
            Ty::union([Ty::EmptyString, Ty::String]),
        );
    }

    #[test]
    fn union_collapses_singleton() {
        assert_eq!(Ty::union([cat()]), cat());
    }

    #[test]
    fn union_absorbs_nothing() {
        assert_eq!(Ty::union([cat(), Ty::Nothing]), cat());
        assert_eq!(
            Ty::union([cat(), Ty::Nothing, dog()]),
            Ty::union([cat(), dog()]),
        );
    }

    #[test]
    fn empty_or_all_nothing_union_is_nothing() {
        assert_eq!(Ty::union([]), Ty::Nothing);
        assert_eq!(Ty::union([Ty::Nothing, Ty::Nothing]), Ty::Nothing);
    }

    // ---- case 1: identity ----------------------------------------------------

    #[test]
    fn identity_is_assignable() {
        assert!(assignable(&int(), &int()));
        assert!(assignable(&cat(), &cat()));
        assert!(assignable(&Ty::Unit, &Ty::Unit));
        assert!(assignable(&list(cat()), &list(cat())));
    }

    #[test]
    fn distinct_nominals_are_not_assignable() {
        // A Dog is never silently a Cat — no width/structural subtyping.
        assert!(!assignable(&dog(), &cat()));
    }

    #[test]
    fn generics_are_invariant() {
        // List<Cat> is unrelated to List<Animal> even though Cat ∈ Animal.
        let animal = Ty::union([cat(), dog()]);
        assert!(!assignable(&list(cat()), &list(animal.clone())));
        assert!(!assignable(&list(animal), &list(cat())));
    }

    // ---- case 2: tag membership into a union ---------------------------------

    #[test]
    fn tag_is_assignable_to_its_union() {
        let animal = Ty::union([cat(), dog()]);
        assert!(assignable(&cat(), &animal));
        assert!(assignable(&dog(), &animal));
        // A non-member is not assignable.
        assert!(!assignable(&fish(), &animal));
    }

    #[test]
    fn sub_union_is_assignable_when_all_members_belong() {
        let cat_dog = Ty::union([cat(), dog()]);
        let cat_dog_fish = Ty::union([cat(), dog(), fish()]);
        assert!(assignable(&cat_dog, &cat_dog_fish));
        // A sub-union with a stranger member is not assignable.
        let cat_fish = Ty::union([cat(), fish()]);
        let cat_dog_only = Ty::union([cat(), dog()]);
        assert!(!assignable(&cat_fish, &cat_dog_only));
    }

    #[test]
    fn cannot_assign_union_to_a_single_tag() {
        let animal = Ty::union([cat(), dog()]);
        assert!(!assignable(&animal, &cat()));
    }

    #[test]
    fn payload_free_variant_flows_into_every_instantiation() {
        // Maybe::None is a member of Maybe<Int> and Maybe<String> alike.
        assert!(assignable(&none(), &maybe(int())));
        assert!(assignable(&none(), &maybe(Ty::String)));
        // Some<Int> is NOT a member of Maybe<String> — distinct tag sets.
        assert!(!assignable(&some(int()), &maybe(Ty::String)));
        // None is not a member of an unrelated union.
        let animal = Ty::union([cat(), dog()]);
        assert!(!assignable(&none(), &animal));
    }

    // ---- case 3: Nothing -----------------------------------------------------

    #[test]
    fn nothing_is_assignable_to_anything() {
        assert!(assignable(&Ty::Nothing, &int()));
        assert!(assignable(&Ty::Nothing, &cat()));
        assert!(assignable(&Ty::Nothing, &Ty::union([cat(), dog()])));
        assert!(assignable(&Ty::Nothing, &Ty::Nothing));
        // ...but only Nothing flows into Nothing.
        assert!(!assignable(&int(), &Ty::Nothing));
    }

    // ---- case 4: the String / EmptyString split ------------------------------

    #[test]
    fn string_split_membership() {
        let text = Ty::union([Ty::String, Ty::EmptyString]);
        assert!(assignable(&Ty::String, &text));
        assert!(assignable(&Ty::EmptyString, &text));
        // The split is non-empty-vs-empty: neither side flows into the other.
        assert!(!assignable(&Ty::EmptyString, &Ty::String));
        assert!(!assignable(&Ty::String, &Ty::EmptyString));
    }

    // ---- no numeric coercion -------------------------------------------------

    #[test]
    fn distinct_integer_widths_do_not_coerce() {
        let i32 = Ty::Primitive(Primitive::I32);
        let i64 = Ty::Primitive(Primitive::I64);
        assert!(!assignable(&i32, &i64));
        assert!(!assignable(&i64, &i32));
        assert!(assignable(&i32, &i32));
    }

    // ---- function types ------------------------------------------------------

    #[test]
    fn fn_types_assign_by_identity_only() {
        let f = Ty::Fn {
            params: vec![int()],
            ret: Box::new(Ty::Primitive(Primitive::Bool)),
        };
        let g = Ty::Fn {
            params: vec![int()],
            ret: Box::new(Ty::Primitive(Primitive::Bool)),
        };
        let h = Ty::Fn {
            params: vec![Ty::String],
            ret: Box::new(Ty::Primitive(Primitive::Bool)),
        };
        assert!(assignable(&f, &g));
        assert!(!assignable(&f, &h));
    }
}
