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
//! TY1 emits **no diagnostic**: assignability is a pure judgment the checker
//! consults; the first fired `E07xx` (an argument-type mismatch) lands with TY2.

use ck_hir::{ActorId, Symbol, TypeId};

mod lift;
pub use lift::{GenericParam, GenericParamMap, lift_required_type_ref, lift_type_ref};

mod signature;
pub use signature::{FnSignature, ParsedModule, SignatureTable, lift_signatures};

mod actor_send;
mod actor_spawn;
mod actor_state;
pub use actor_state::actor_state_seeds;
mod check;
mod check_block;
mod check_lit;
mod check_util;
mod coherence;
mod construct;
mod diag;
mod field_access;
mod field_defaults;
mod fields;
mod generic_call;
mod instantiate;
mod let_pattern;
mod loops;
mod match_check;
pub use match_check::read_variant_pattern_head;
mod match_list;
mod method_call;
mod narrow;
mod panic_raise;
mod payload;
mod predicate;
mod predicate_check;
mod receive_body;
pub use receive_body::check_receive_body;
mod receive_set;
mod render;
mod spawn_sig;
pub use render::{TyDisplay, display};
mod trait_methods;
mod turbofish;
pub use turbofish::{read_call_turbofish_head, read_call_turbofish_type};
mod value_turbofish;
mod variant_ctor;
pub use check::{GenericInst, TypeckResults, check_fn_body, check_slot_body};
pub use coherence::{ProjectCoherenceTable, Satisfies, build_coherence_table};
pub use fields::{FieldTypeTable, build_field_types, check_field_rules};
pub use method_call::ResolvedMethod;
pub use panic_raise::is_raise_op;
pub use payload::{PayloadTypeTable, build_payload_types};
pub use predicate::{Predicate, PredicateBound, lift_where_predicates};
pub use receive_set::{
    ReceiveEntry, ReceiveSetTable, build_receive_sets, check_receive_slot_uniqueness,
    receive_message_ty,
};
pub use spawn_sig::{SpawnSig, SpawnSigTable, build_spawn_sigs};
pub use trait_methods::{TraitMethodSig, TraitMethodTable, build_trait_methods};

mod driver;
pub use driver::{ModuleTypecheck, type_check_module};

mod arena_size;
pub use arena_size::{
    ArenaSize, CallGraph, CallNode, CallStack, InternerLayout, Mailbox, TypeLayout, TypeSize,
    UnboundedComponent, UnboundedReason, arena_size, assemble_arena, capture_size, deepest_chain,
    deepest_chain_rec, frame_size, scalar_width, type_size,
};
pub use field_defaults::check_field_defaults;

mod recursion;
pub use instantiate::substitute_ty;
pub use recursion::{RecGraph, RecNode, RecursionReport, analyze_recursion};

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
    /// The byte — the third `Memory` machine-op width (MA1.4): `load::<U8>`
    /// zero-extends to the word, `store::<U8>` truncates, `size_of::<U8>` = 1.
    U8,
    U16,
    Bool,
    Char,
    F64,
}

/// A compile-time **value** that fills a named lowercase value parameter (the
/// `12` in `List<Int, 12>`). Only literals are representable today — the
/// `const`-evaluation rules ([open-questions #25]) lift this to const-param
/// values and size arithmetic later.
///
/// [open-questions #25]: ../../../../docs/open-questions.md
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ConstValue {
    /// An integer literal value argument (`12`, `4096`).
    Int(u64),
}

/// The discriminant of a [`Ty::Existential`] — the closed, non-extensible set
/// of existential types the language admits. There is exactly one today, the
/// built-in [`Error`](ExistentialKind::Error); the enum is named (rather than
/// `Ty` carrying a bare `Error` case) so the future meta-substrate payload
/// existentials (`MetaEvent` / `TaggedValue`) slot in without reshaping `Ty`
/// (`docs/impl/type-system/TY8-or-surface-and-panic-payloads.md` — "Existential
/// variant's place in the IR", locked 2026-05-28).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ExistentialKind {
    /// The built-in `Error` existential — "some value implementing `Error`".
    /// Bound by `trap(e: _)` / `trap(e: Error)`, the type of a `cause` field
    /// and a three-arg `Panic::raise`'s `cause`. Opaque under [`assignable`]
    /// (identity only); its concrete type is recovered by an exhaustive `match`
    /// whose open tag set forces a `_` arm.
    Error,
}

/// The target of a [`Ty::Actor`] reference — which actor's receive set a
/// `send` through this reference is checked against (`MA2c`).
///
/// Manifest-only, like everything in this checker: a
/// [`Declared`](ActorTarget::Declared) target comes from a type annotation
/// naming an actor (`w: World` — the mock-as-parameter surface counter/snake
/// write), and the [`Opaque`](ActorTarget::Opaque) target is the ambient
/// `sender` inside a `receive` body ("the actor that sent the current message,
/// as an opaque `Actor<_>` suitable for fire-and-forget replies" —
/// `docs/actors.md` · "Inside any receive"). Nothing is ever inferred; there
/// is no subtyping between the two (an `Actor<_>` is not an `Actor<T>`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ActorTarget {
    /// `Actor<Counter>` — a reference to the declared actor; `send` checks the
    /// message against that actor's receive set (E0736 on a miss).
    Declared(ActorId),
    /// `Actor<_>` — the ambient `sender`. Which actor it names is a runtime
    /// fact, so a send through it is fire-and-forget: unchecked by design
    /// ("for typed reply, embed the reply channel in the message").
    Opaque,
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
    /// A **value** type-argument — the `12` in `List<Int, 12>` — pinning a
    /// named lowercase value parameter (`size: Size`). Carries the parameter
    /// name (`size`), its declared type (`Size`), and the literal value.
    /// Appears only inside a [`Nominal`](Ty::Nominal)'s `args`, never as a
    /// standalone expression type. Identity is by value: `List<Int, 12>` and
    /// `List<Int, 13>` are distinct types, the same invariance the type
    /// arguments already have.
    Value {
        name: Symbol,
        ty: Box<Ty>,
        value: ConstValue,
    },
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
    /// A **closed existential** — "some value of a closed, link-time-total set of
    /// types", recovered by an exhaustive `match`. The only one the language
    /// admits is [`Error`](ExistentialKind::Error); there is no `dyn Trait`. It
    /// is **opaque** under [`assignable`] (case-1 identity with itself only — no
    /// width into or out of it); the runtime tag is read by a `match` whose tag
    /// set is open, so that match must carry a `_` arm (E0719). A concrete type
    /// composing `Error` packs into it only at the explicit
    /// [`Panic::raise`](crate::panic_raise) `cause` site, where the interner is in
    /// hand to verify the `composes Error` relation — never as a general
    /// `assignable` rule (`docs/impl/type-system/TY8-or-surface-and-panic-payloads.md`).
    Existential(ExistentialKind),
    /// An **actor reference** — the `Actor<T>` of `docs/actors.md` ("value-like
    /// reference; the thing `send()` is called on"), `MA2c`'s manifest value
    /// type. Sourced only from manifest annotation sites (a parameter / `let`
    /// / return annotation naming a declared actor) and from the ambient
    /// `sender` binder inside a `receive` body (the opaque `Actor<_>`).
    /// Identity-only under [`assignable`] (case 1): no subtyping, no width,
    /// and the opaque reference is not interchangeable with a declared one.
    /// The actor's field surface (mock `state` reads like `c.count`) is not
    /// typed yet — a field access on an actor reference fail-softs to
    /// [`Unknown`](Ty::Unknown), the declared mock-typing residue.
    Actor(ActorTarget),
    /// The checker-internal **fail-soft sentinel** — a type the upstream
    /// resolver could not pin down (an unresolved reference, an unsupported
    /// type-position shape, an `Unsupported` HIR placeholder, …). It is not a
    /// source-spellable type and is **not** a fifth case of [`assignable`];
    /// the four-case relation in `docs/impl/type-system/type-representation.md`
    /// still names the language's whole model. `Unknown` is **absorbing**: a
    /// composite that would contain it collapses to `Unknown` at construction,
    /// so the invariant is that `Unknown` only ever appears at the top of a
    /// `Ty`. The one short-circuit in [`assignable`] then suppresses cascades:
    /// upstream already reported the real error, so neither side of an
    /// assignability check involving `Unknown` raises another. Distinct from
    /// [`Nothing`](Ty::Nothing), which a union *drops*; `Unknown` *poisons*.
    Unknown,
}

impl Ty {
    /// Build a [`Ty::Nominal`] with the absorbing-`Unknown` rule applied: a
    /// nominal whose type arguments include [`Ty::Unknown`] collapses to
    /// `Ty::Unknown`. Use this constructor instead of the variant directly so
    /// the "no nested `Unknown`" invariant holds at every call site.
    #[must_use]
    pub fn nominal(id: TypeId, args: Vec<Ty>) -> Ty {
        if args.iter().any(|a| matches!(a, Ty::Unknown)) {
            return Ty::Unknown;
        }
        Ty::Nominal { id, args }
    }

    /// Build a [`Ty::Fn`] with the absorbing-`Unknown` rule applied: any
    /// `Unknown` in `params` or `ret` collapses the whole function type to
    /// `Ty::Unknown`. Mirrors [`Ty::nominal`].
    #[must_use]
    pub fn func(params: Vec<Ty>, ret: Ty) -> Ty {
        if matches!(ret, Ty::Unknown) || params.iter().any(|p| matches!(p, Ty::Unknown)) {
            return Ty::Unknown;
        }
        Ty::Fn {
            params,
            ret: Box::new(ret),
        }
    }
}

impl Ty {
    /// Build a **normalized** union from `members`.
    ///
    /// Applies, in order: flatten nested unions, absorb `Nothing` (it adds no
    /// inhabitant), deduplicate, sort by the canonical key, then collapse — a
    /// one-member union *is* that member, and an empty union (every member was
    /// `Nothing`) is [`Nothing`](Ty::Nothing). The result is therefore never a
    /// single-member [`Union`](Ty::Union).
    ///
    /// **`Unknown` poisons.** If any input member is [`Ty::Unknown`] the union
    /// collapses to `Unknown`, overriding the normalization above. This keeps
    /// the "no nested `Unknown`" invariant the rest of TY2 relies on: an
    /// `Unknown` only ever appears at the top of a `Ty`.
    #[must_use]
    pub fn union(members: impl IntoIterator<Item = Ty>) -> Ty {
        let mut leaves = Vec::new();
        for m in members {
            if matches!(m, Ty::Unknown) {
                return Ty::Unknown;
            }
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
    // TY2 fail-soft short-circuit: an `Unknown` on either side suppresses the
    // cascade. The upstream pass already reported the real error; the checker
    // would otherwise emit a second, derived diagnostic with no extra signal.
    // This is the **implementation's** short-circuit, not a fifth semantic
    // case — see the keystone in `docs/impl/type-system/type-representation.md`.
    if matches!(from, Ty::Unknown) || matches!(to, Ty::Unknown) {
        return true;
    }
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
    use ck_hir::Interner;

    // ---- construction helpers ------------------------------------------------

    fn nominal(id: u32, args: Vec<Ty>) -> Ty {
        Ty::nominal(TypeId(id), args)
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
    /// A `size: Size` value argument pinned to `n` — `Size` is nominal id 30,
    /// the value-parameter name is symbol id 0 (a fixed test sentinel).
    fn size_val(n: u64) -> Ty {
        Ty::Value {
            name: Symbol(0),
            ty: Box::new(nominal(30, vec![])),
            value: ConstValue::Int(n),
        }
    }
    /// `List<Int, n>` — a bounded list carrying its size as a value argument.
    fn bounded_list(n: u64) -> Ty {
        nominal(20, vec![int(), size_val(n)])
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
    fn error_existential_is_identity_only() {
        // The closed `Error` existential is opaque under `assignable`: identity
        // with itself, but no width into or out of a concrete error (recovery is
        // by `match`, and packing happens only at the `Panic::raise` cause site).
        let err = Ty::Existential(ExistentialKind::Error);
        assert!(assignable(&err, &err));
        assert!(!assignable(&cat(), &err));
        assert!(!assignable(&err, &cat()));
        // `Nothing` still flows in (case 3), and the existential is an ordinary
        // member of a union it belongs to (case 2).
        assert!(assignable(&Ty::Nothing, &err));
        assert!(assignable(&err, &Ty::union([err.clone(), cat()])));
    }

    #[test]
    fn actor_references_are_identity_only() {
        // MA2c: an actor reference is manifest and identity-only — no width,
        // no subtyping. Two declared actors' references are distinct types,
        // the opaque `sender` (`Actor<_>`) is not interchangeable with a
        // declared reference in either direction, and `Nothing` still flows
        // in (case 3 — the send_pending bootstrap channel).
        let counter = Ty::Actor(ActorTarget::Declared(ActorId(0)));
        let world = Ty::Actor(ActorTarget::Declared(ActorId(1)));
        let opaque = Ty::Actor(ActorTarget::Opaque);
        assert!(assignable(&counter, &counter));
        assert!(assignable(&opaque, &opaque));
        assert!(!assignable(&counter, &world));
        assert!(!assignable(&opaque, &counter));
        assert!(!assignable(&counter, &opaque));
        assert!(!assignable(&cat(), &counter));
        assert!(assignable(&Ty::Nothing, &counter));
    }

    #[test]
    fn generics_are_invariant() {
        // List<Cat> is unrelated to List<Animal> even though Cat ∈ Animal.
        let animal = Ty::union([cat(), dog()]);
        assert!(!assignable(&list(cat()), &list(animal.clone())));
        assert!(!assignable(&list(animal), &list(cat())));
    }

    #[test]
    fn value_args_are_invariant_in_identity() {
        // `List<Int, 12>` and `List<Int, 13>` are distinct types — value
        // arguments are part of identity, the same as type arguments
        // (docs/types.md · "Collections carry a maximum size").
        assert!(assignable(&bounded_list(12), &bounded_list(12)));
        assert_ne!(bounded_list(12), bounded_list(13));
        assert!(!assignable(&bounded_list(12), &bounded_list(13)));
        assert!(!assignable(&bounded_list(13), &bounded_list(12)));
    }

    #[test]
    fn value_arg_renders_as_its_literal() {
        // A value argument renders as its literal (`List<Int, 12>` → `12`).
        let interner = Interner::new();
        assert_eq!(format!("{}", display(&size_val(12), &interner)), "12");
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

    // ---- TY2: `Unknown` is the absorbing fail-soft sentinel ------------------

    #[test]
    fn unknown_short_circuits_assignable_on_either_side() {
        // Either side `Unknown` → vacuously assignable (no cascade).
        assert!(assignable(&Ty::Unknown, &int()));
        assert!(assignable(&int(), &Ty::Unknown));
        assert!(assignable(&Ty::Unknown, &Ty::Unknown));
    }

    #[test]
    fn union_poisoned_by_unknown_collapses_to_unknown() {
        // `Unknown` poisons a union — distinct from `Nothing`, which a union
        // *drops*.
        assert_eq!(Ty::union([cat(), Ty::Unknown]), Ty::Unknown);
        assert_eq!(Ty::union([Ty::Unknown, cat(), dog()]), Ty::Unknown);
        // Sanity check: `Nothing` is still dropped, not absorbed.
        assert_eq!(Ty::union([cat(), Ty::Nothing]), cat());
    }

    #[test]
    fn nominal_constructor_absorbs_unknown_argument() {
        // `List<_>` (an unknown argument) collapses the whole nominal to
        // `Unknown` rather than nesting an `Unknown` inside.
        let lifted = Ty::nominal(TypeId(20), vec![Ty::Unknown]);
        assert_eq!(lifted, Ty::Unknown);
        // A clean argument list is preserved unchanged.
        let clean = Ty::nominal(TypeId(20), vec![cat()]);
        assert_eq!(clean, list(cat()));
    }

    #[test]
    fn display_renders_each_variant_in_its_keyword_form() {
        let mut i = Interner::new();
        let cat_name = i.intern("Cat");
        let cat_id = i.alloc_type(ck_hir::TypeData {
            name: cat_name,
            span: ck_span::Span::new(ck_span::FileId(0), ck_span::BytePos(0), ck_span::BytePos(3)),
        });
        let dog_name = i.intern("Dog");
        let dog_id = i.alloc_type(ck_hir::TypeData {
            name: dog_name,
            span: ck_span::Span::new(ck_span::FileId(0), ck_span::BytePos(3), ck_span::BytePos(6)),
        });
        let list_name = i.intern("List");
        let list_id = i.alloc_type(ck_hir::TypeData {
            name: list_name,
            span: ck_span::Span::new(
                ck_span::FileId(0),
                ck_span::BytePos(6),
                ck_span::BytePos(10),
            ),
        });

        let cat_nominal = Ty::nominal(cat_id, vec![]);
        let dog_nominal = Ty::nominal(dog_id, vec![]);
        assert_eq!(
            format!("{}", display(&Ty::Primitive(Primitive::Int), &i)),
            "Int"
        );
        assert_eq!(format!("{}", display(&Ty::String, &i)), "String");
        assert_eq!(format!("{}", display(&Ty::EmptyString, &i)), "EmptyString");
        assert_eq!(format!("{}", display(&Ty::Unit, &i)), "Unit");
        assert_eq!(format!("{}", display(&Ty::Nothing, &i)), "Nothing");
        assert_eq!(format!("{}", display(&Ty::Unknown, &i)), "_");
        assert_eq!(
            format!("{}", display(&Ty::Existential(ExistentialKind::Error), &i)),
            "Error"
        );
        assert_eq!(format!("{}", display(&cat_nominal, &i)), "Cat");
        let list_int = Ty::nominal(list_id, vec![Ty::Primitive(Primitive::Int)]);
        assert_eq!(format!("{}", display(&list_int, &i)), "List<Int>");
        let animal = Ty::union([cat_nominal.clone(), dog_nominal.clone()]);
        // Canonical-order render: members are sorted by `Ty`'s `Ord` key, so a
        // stable string is fine to assert even though source order can differ.
        let rendered = format!("{}", display(&animal, &i));
        assert!(rendered == "Cat or Dog" || rendered == "Dog or Cat");
        assert_eq!(
            format!(
                "{}",
                display(
                    &Ty::func(
                        vec![Ty::Primitive(Primitive::Int)],
                        Ty::Primitive(Primitive::Bool)
                    ),
                    &i,
                ),
            ),
            "Fn(Int) -> Bool",
        );
    }

    #[test]
    fn actor_reference_renders_in_the_documented_actor_form() {
        // MA2c: an actor reference renders as `Actor<T>` (docs/actors.md ·
        // "Actor IDs and references"); the ambient `sender` is the opaque
        // `Actor<_>`.
        let mut i = Interner::new();
        let counter_name = i.intern("Counter");
        let counter_id = i.alloc_actor(ck_hir::ActorData {
            name: counter_name,
            span: ck_span::Span::new(
                ck_span::FileId(0),
                ck_span::BytePos(10),
                ck_span::BytePos(17),
            ),
        });
        assert_eq!(
            format!(
                "{}",
                display(&Ty::Actor(ActorTarget::Declared(counter_id)), &i)
            ),
            "Actor<Counter>"
        );
        assert_eq!(
            format!("{}", display(&Ty::Actor(ActorTarget::Opaque), &i)),
            "Actor<_>"
        );
    }

    #[test]
    fn fn_constructor_absorbs_unknown_in_params_or_ret() {
        // Either an `Unknown` parameter or an `Unknown` return collapses the
        // function type to `Unknown`.
        assert_eq!(Ty::func(vec![Ty::Unknown], int()), Ty::Unknown);
        assert_eq!(Ty::func(vec![int()], Ty::Unknown), Ty::Unknown);
        // A clean signature builds the expected `Fn` shape.
        let f = Ty::func(vec![int()], Ty::String);
        assert_eq!(
            f,
            Ty::Fn {
                params: vec![int()],
                ret: Box::new(Ty::String),
            }
        );
    }
}
