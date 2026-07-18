//! The [`Ty`] type representation — how the checker reasons about a type — plus
//! its absorbing-`Unknown` constructors and union normalization ([`Ty::union`]).
//!
//! The assignability relation over `Ty` lives next door in [`crate::assignable`].

use ck_hir::{Symbol, TypeId};

use crate::{ActorTarget, ConstValue, ExistentialKind, TypeVarId};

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
    // There is deliberately NO `Primitive` variant (and no scalar tag of any
    // kind): every scalar is a declared `Floor.ck` leaf `newtype` and types as
    // an ordinary [`Nominal`](Ty::Nominal); its machine facts live in the
    // interner's leaf registry (`ck_hir::LeafRepr`), read by shape, never by
    // name (`slice_primitives.md` Step 4 — the collapse is load-bearing; do
    // not reintroduce a scalar variant).
    //
    // There is likewise NO `String` / `EmptyString` variant: `String` is the
    // ordinary `newtype String<size: Size> = (| position, len |)` declared in
    // `Types.ck`, typing as `Nominal { String, [Value size] }`; the empty
    // string is the `record EmptyString {}`, typing as `Nominal { EmptyString,
    // [] }`. A `String` / `EmptyString` value is recognized downstream by its
    // well-known [`TypeId`] (`Interner::is_string_or_empty`), by shape never by
    // name (`values_02` §4a/§5 — the KILL of debt #3).
    /// A nominal record, a lowered `data` variant, or a **scalar leaf**: a
    /// [`TypeId`] plus its type arguments. Type arguments are **invariant**:
    /// `List<Cat>` and `List<Animal>` are unrelated types.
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
    /// The **unnamed** structural `Tuple` — the compiler-known positional,
    /// heterogeneous, variadic-arity product spelled `Tuple<Int, String>` (and
    /// the type a positional tuple *literal* `(| 1, "hi" |)` synthesizes to).
    /// Identity is by the ordered component types; there are no labels. This is
    /// the first of the three tuple forms of `plan_values_02.md` §2a — distinct
    /// from the **named** tuple ([`NamedTuple`](Ty::NamedTuple)). Assignability
    /// is component-wise (same arity, each component assignable), consistent with
    /// the invariant identity the tuple already has. Built through [`Ty::tuple`]
    /// so the absorbing-`Unknown` rule holds.
    Tuple(Vec<Ty>),
    /// The **named** tuple — the sealed, record-like product spelled
    /// `(| position: u8, size: usize |)` in type position (`plan_values_02.md`
    /// §2a). Unlike [`Tuple`](Ty::Tuple) its components are addressed **by name**
    /// (`s.size` typing honestly, [`crate::field_access`]); unlike a `record` it
    /// is **sealed** — it can never appear as an impl-head type argument, a seal
    /// enforced at [`register_impl`](crate::coherence) by **E0745**. Carries the
    /// label→type pairs in source order. A positional tuple *literal* still types
    /// against a named slot component-wise (the §2a rule: "a tuple literal is
    /// positional and types against either spelling of the slot"), so
    /// [`assignable`](crate::assignable) bridges `Tuple`↔`NamedTuple`. Built
    /// through [`Ty::named_tuple`] so the absorbing-`Unknown` rule holds.
    NamedTuple(Vec<(Symbol, Ty)>),
    /// The uninhabited bottom type: a value that can never exist, usable where
    /// any type is expected (`docs/types.md` — the `Nothing` type).
    Nothing,
    /// The one-value type.
    Unit,
    /// A **closed existential** — "some value of a closed, link-time-total set of
    /// types", recovered by an exhaustive `match`. The only one the language
    /// admits is [`Error`](ExistentialKind::Error); there is no `dyn Trait`. It
    /// is **opaque** under [`assignable`](crate::assignable) (case-1 identity
    /// with itself only — no width into or out of it); the runtime tag is read
    /// by a `match` whose tag set is open, so that match must carry a `_` arm
    /// (E0719). A concrete type composing `Error` packs into it only at the
    /// explicit [`Panic::raise`](crate::panic_raise) `cause` site, where the
    /// interner is in hand to verify the `composes Error` relation — never as a
    /// general `assignable` rule
    /// (`docs/impl/type-system/TY8-or-surface-and-panic-payloads.md`).
    Existential(ExistentialKind),
    /// An **actor reference** — the `Actor<T>` of `docs/actors.md` ("value-like
    /// reference; the thing `send()` is called on"), `MA2c`'s manifest value
    /// type. Sourced only from manifest annotation sites (a parameter / `let`
    /// / return annotation naming a declared actor) and from the ambient
    /// `sender` binder inside a `receive` body (the opaque `Actor<_>`).
    /// Identity-only under [`assignable`](crate::assignable) (case 1): no
    /// subtyping, no width, and the opaque reference is not interchangeable with
    /// a declared one. The actor's field surface (mock `state` reads like
    /// `c.count`) is not typed yet — a field access on an actor reference
    /// fail-softs to [`Unknown`](Ty::Unknown), the declared mock-typing residue.
    Actor(ActorTarget),
    /// The checker-internal **fail-soft sentinel** — a type the upstream
    /// resolver could not pin down (an unresolved reference, an unsupported
    /// type-position shape, an `Unsupported` HIR placeholder, …). It is not a
    /// source-spellable type and is **not** a fifth case of
    /// [`assignable`](crate::assignable); the four-case relation in
    /// `docs/impl/type-system/type-representation.md` still names the language's
    /// whole model. `Unknown` is **absorbing**: a composite that would contain
    /// it collapses to `Unknown` at construction, so the invariant is that
    /// `Unknown` only ever appears at the top of a `Ty`. The one short-circuit
    /// in [`assignable`](crate::assignable) then suppresses cascades: upstream
    /// already reported the real error, so neither side of an assignability
    /// check involving `Unknown` raises another. Distinct from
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

    /// Build a [`Ty::Tuple`] with the absorbing-`Unknown` rule applied: a tuple
    /// whose components include [`Ty::Unknown`] collapses to `Ty::Unknown`.
    /// Mirrors [`Ty::nominal`] / [`Ty::func`] so the "no nested `Unknown`"
    /// invariant holds at every construction site.
    #[must_use]
    pub fn tuple(components: Vec<Ty>) -> Ty {
        if components.iter().any(|c| matches!(c, Ty::Unknown)) {
            return Ty::Unknown;
        }
        Ty::Tuple(components)
    }

    /// Build a [`Ty::NamedTuple`] with the absorbing-`Unknown` rule applied: a
    /// named tuple any of whose component types is [`Ty::Unknown`] collapses to
    /// `Ty::Unknown`. Mirrors [`Ty::tuple`] so the "no nested `Unknown`"
    /// invariant holds at every construction site — the labels are irrelevant to
    /// the absorbing check (only the component types can poison).
    #[must_use]
    pub fn named_tuple(components: Vec<(Symbol, Ty)>) -> Ty {
        if components.iter().any(|(_, c)| matches!(c, Ty::Unknown)) {
            return Ty::Unknown;
        }
        Ty::NamedTuple(components)
    }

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
