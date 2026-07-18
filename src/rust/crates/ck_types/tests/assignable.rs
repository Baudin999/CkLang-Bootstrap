//! Union normalization + the four-case [`assignable`] relation + `Ty` display,
//! exercised over `ck_types`' public API. Lifted out of `lib.rs` (which is now a
//! thin orchestrator) into an integration test — idiomatic, since `assignable`
//! / `display` / the type IR are all public.

use ck_hir::{ActorData, ActorId, Interner, Symbol, TypeData, TypeId};
use ck_span::{BytePos, FileId, Span};
use ck_types::{ActorTarget, ConstValue, ExistentialKind, Ty, assignable, display};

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
/// The default-int leaf as a fabricated nominal id — post-`slice_primitives`
/// a scalar is an ordinary declared nominal, and assignability is identity,
/// so no repr registration is needed for these relation proofs.
fn int() -> Ty {
    nominal(100, vec![])
}
/// Two distinct nominal stand-ins (values V4 — `String`/`EmptyString` are now
/// ordinary nominals, so the relation proofs use plain distinct nominals; the
/// assignability laws below are the generic nominal-invariance ones, not a
/// String carve-out).
fn str_ty() -> Ty {
    nominal(40, vec![])
}
fn empty_ty() -> Ty {
    nominal(41, vec![])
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
        Ty::union([str_ty(), empty_ty()]),
        Ty::union([empty_ty(), str_ty()]),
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
    assert!(assignable(&none(), &maybe(str_ty())));
    // Some<Int> is NOT a member of Maybe<String> — distinct tag sets.
    assert!(!assignable(&some(int()), &maybe(str_ty())));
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
    let text = Ty::union([str_ty(), empty_ty()]);
    assert!(assignable(&str_ty(), &text));
    assert!(assignable(&empty_ty(), &text));
    // The split is non-empty-vs-empty: neither side flows into the other.
    assert!(!assignable(&empty_ty(), &str_ty()));
    assert!(!assignable(&str_ty(), &empty_ty()));
}

// ---- no numeric coercion -------------------------------------------------

#[test]
fn distinct_integer_widths_do_not_coerce() {
    // Two distinct leaf nominals (`i32` / `i64` as fabricated ids): distinct
    // declared types never coerce — the same case-1 identity every nominal has.
    let i32 = nominal(101, vec![]);
    let i64 = nominal(102, vec![]);
    assert!(!assignable(&i32, &i64));
    assert!(!assignable(&i64, &i32));
    assert!(assignable(&i32, &i32));
}

// The `f*`-family symmetry/non-coercion proof lives in `tests/float_family.rs`.

// ---- function types ------------------------------------------------------

#[test]
fn fn_types_assign_by_identity_only() {
    let bool_ty = nominal(103, vec![]);
    let f = Ty::Fn {
        params: vec![int()],
        ret: Box::new(bool_ty.clone()),
    };
    let g = Ty::Fn {
        params: vec![int()],
        ret: Box::new(bool_ty.clone()),
    };
    let h = Ty::Fn {
        params: vec![str_ty()],
        ret: Box::new(bool_ty),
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
fn tuple_constructor_absorbs_unknown_component() {
    // A tuple whose component is `Unknown` collapses to `Unknown`, mirroring the
    // nominal / fn constructors — the "no nested `Unknown`" invariant.
    assert_eq!(Ty::tuple(vec![int(), Ty::Unknown]), Ty::Unknown);
    // A clean component list builds the expected structural tuple.
    assert_eq!(
        Ty::tuple(vec![int(), str_ty()]),
        Ty::Tuple(vec![int(), str_ty()])
    );
}

#[test]
fn tuple_assignability_is_component_wise() {
    // Identity: same ordered component types are assignable (case 1).
    let a = Ty::tuple(vec![int(), str_ty()]);
    assert!(assignable(&a, &a));
    // Component-wise: each component assignable, same arity (case 5). `Nothing`
    // flows into any component; a member flows into a per-component union.
    let with_nothing = Ty::tuple(vec![Ty::Nothing, str_ty()]);
    assert!(assignable(&with_nothing, &a));
    let text_union = Ty::tuple(vec![int(), Ty::union([str_ty(), empty_ty()])]);
    let text_member = Ty::tuple(vec![int(), str_ty()]);
    assert!(assignable(&text_member, &text_union));
    // Arity mismatch is NOT assignable (no width subtyping).
    let shorter = Ty::tuple(vec![int()]);
    assert!(!assignable(&shorter, &a));
    // A component mismatch is not assignable.
    let mismatch = Ty::tuple(vec![str_ty(), str_ty()]);
    assert!(!assignable(&mismatch, &a));
}

#[test]
fn tuple_renders_in_source_form() {
    let mut i = Interner::new();
    let span = Span::new(FileId(0), BytePos(0), BytePos(0));
    let int_name = i.intern("i64");
    let int_id = i.alloc_type(TypeData {
        name: int_name,
        span,
    });
    let bool_name = i.intern("Bool");
    let bool_id = i.alloc_type(TypeData {
        name: bool_name,
        span,
    });
    // `String` is now an ordinary declared nominal — it renders by its interner
    // name, so register a `String` type here (values V4).
    let string_name = i.intern("String");
    let string_id = i.alloc_type(TypeData {
        name: string_name,
        span,
    });
    let t = Ty::tuple(vec![
        Ty::nominal(int_id, vec![]),
        Ty::nominal(string_id, vec![]),
        Ty::nominal(bool_id, vec![]),
    ]);
    assert_eq!(format!("{}", display(&t, &i)), "(| i64, String, Bool |)");
}

// ---- named tuples (plan_values_02 §2a — the sealed, record-like spelling) ---

/// A named tuple `(| labels[i]: components[i] |)` — labels as `Symbol`
/// sentinels (assignability is label-agnostic, so the ids need only be
/// distinct where a test cares).
fn named(components: Vec<(u32, Ty)>) -> Ty {
    Ty::named_tuple(
        components
            .into_iter()
            .map(|(s, t)| (Symbol(s), t))
            .collect(),
    )
}

#[test]
fn named_tuple_constructor_absorbs_unknown_component() {
    // A named tuple whose component type is `Unknown` collapses to `Unknown`,
    // mirroring `Ty::tuple` / `Ty::nominal` (the "no nested `Unknown`" rule) —
    // the label is irrelevant to the absorbing check.
    assert_eq!(named(vec![(0, int()), (1, Ty::Unknown)]), Ty::Unknown);
    // A clean component list builds the named tuple, labels preserved.
    assert_eq!(
        named(vec![(0, int()), (1, str_ty())]),
        Ty::NamedTuple(vec![(Symbol(0), int()), (Symbol(1), str_ty())])
    );
}

#[test]
fn positional_literal_bridges_into_named_return_slot() {
    // The `Alloc.ck` tripwire (S1–S3): a positional tuple LITERAL (`Ty::Tuple`,
    // §2a "a tuple literal is positional") flows into a NAMED return slot
    // (`Ty::NamedTuple`) component-wise. `fn alloc() -> (| handle: Handle,
    // arena: Arena |)` returning `(| h, a |)` must stay legal.
    let handle = nominal(200, vec![]);
    let arena = nominal(201, vec![]);
    let positional = Ty::tuple(vec![handle.clone(), arena.clone()]);
    let named_slot = named(vec![(0, handle.clone()), (1, arena.clone())]);
    assert!(assignable(&positional, &named_slot), "literal → named slot");
    // The bridge is symmetric (NamedTuple ↔ Tuple).
    assert!(assignable(&named_slot, &positional), "named → positional");
    // Per-component `Nothing` / union flow crosses the bridge, same as `Tuple`.
    let with_nothing = Ty::tuple(vec![Ty::Nothing, arena.clone()]);
    assert!(assignable(&with_nothing, &named_slot));
    // Arity mismatch is not assignable (no width subtyping).
    let shorter = Ty::tuple(vec![handle.clone()]);
    assert!(!assignable(&shorter, &named_slot));
    // A component-type mismatch is not assignable.
    let mismatch = Ty::tuple(vec![arena, handle]);
    assert!(!assignable(&mismatch, &named_slot));
}

#[test]
fn named_tuple_to_named_tuple_is_component_wise() {
    // Two named tuples assign component-wise, positional; labels never gate the
    // relation (identity, case 1, is where labels are load-bearing). Differing
    // labels but matching component types still assign.
    let a = named(vec![(0, int()), (1, str_ty())]);
    assert!(assignable(&a, &a));
    let diff_labels = named(vec![(7, int()), (8, str_ty())]);
    assert!(assignable(&a, &diff_labels));
    // Per-component union membership crosses.
    let text_union = named(vec![(0, int()), (1, Ty::union([str_ty(), empty_ty()]))]);
    assert!(assignable(&a, &text_union));
    // A component-type mismatch is not assignable.
    let mismatch = named(vec![(0, str_ty()), (1, str_ty())]);
    assert!(!assignable(&mismatch, &a));
}

#[test]
fn named_tuple_renders_with_labels() {
    let mut i = Interner::new();
    let span = Span::new(FileId(0), BytePos(0), BytePos(0));
    let pos_label = i.intern("position");
    let size_label = i.intern("size");
    let u8_name = i.intern("u8");
    let u8_id = i.alloc_type(TypeData {
        name: u8_name,
        span,
    });
    let usize_name = i.intern("usize");
    let usize_id = i.alloc_type(TypeData {
        name: usize_name,
        span,
    });
    let t = Ty::named_tuple(vec![
        (pos_label, Ty::nominal(u8_id, vec![])),
        (size_label, Ty::nominal(usize_id, vec![])),
    ]);
    // The named tuple renders in its source form — labels ARE part of identity.
    assert_eq!(
        format!("{}", display(&t, &i)),
        "(| position: u8, size: usize |)"
    );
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
    let cat_id = i.alloc_type(TypeData {
        name: cat_name,
        span: Span::new(FileId(0), BytePos(0), BytePos(3)),
    });
    let dog_name = i.intern("Dog");
    let dog_id = i.alloc_type(TypeData {
        name: dog_name,
        span: Span::new(FileId(0), BytePos(3), BytePos(6)),
    });
    let list_name = i.intern("List");
    let list_id = i.alloc_type(TypeData {
        name: list_name,
        span: Span::new(FileId(0), BytePos(6), BytePos(10)),
    });

    let int_name = i.intern("i64");
    let int_id = i.alloc_type(TypeData {
        name: int_name,
        span: Span::new(FileId(0), BytePos(10), BytePos(13)),
    });
    let bool_name = i.intern("Bool");
    let bool_id = i.alloc_type(TypeData {
        name: bool_name,
        span: Span::new(FileId(0), BytePos(13), BytePos(17)),
    });
    // `String` / `EmptyString` are now ordinary declared nominals (values V4),
    // rendering by their interner name — register them here.
    let string_name = i.intern("String");
    let string_id = i.alloc_type(TypeData {
        name: string_name,
        span: Span::new(FileId(0), BytePos(17), BytePos(23)),
    });
    let empty_name = i.intern("EmptyString");
    let empty_id = i.alloc_type(TypeData {
        name: empty_name,
        span: Span::new(FileId(0), BytePos(23), BytePos(34)),
    });
    let int_nominal = Ty::nominal(int_id, vec![]);
    let bool_nominal = Ty::nominal(bool_id, vec![]);
    let cat_nominal = Ty::nominal(cat_id, vec![]);
    let dog_nominal = Ty::nominal(dog_id, vec![]);
    // A scalar leaf is an ordinary nominal: it renders by its declared name.
    assert_eq!(format!("{}", display(&int_nominal, &i)), "i64");
    assert_eq!(
        format!("{}", display(&Ty::nominal(string_id, vec![]), &i)),
        "String"
    );
    assert_eq!(
        format!("{}", display(&Ty::nominal(empty_id, vec![]), &i)),
        "EmptyString"
    );
    assert_eq!(format!("{}", display(&Ty::Unit, &i)), "Unit");
    assert_eq!(format!("{}", display(&Ty::Nothing, &i)), "Nothing");
    assert_eq!(format!("{}", display(&Ty::Unknown, &i)), "_");
    assert_eq!(
        format!("{}", display(&Ty::Existential(ExistentialKind::Error), &i)),
        "Error"
    );
    assert_eq!(format!("{}", display(&cat_nominal, &i)), "Cat");
    let list_int = Ty::nominal(list_id, vec![int_nominal.clone()]);
    assert_eq!(format!("{}", display(&list_int, &i)), "List<i64>");
    let animal = Ty::union([cat_nominal.clone(), dog_nominal.clone()]);
    // Canonical-order render: members are sorted by `Ty`'s `Ord` key, so a
    // stable string is fine to assert even though source order can differ.
    let rendered = format!("{}", display(&animal, &i));
    assert!(rendered == "Cat or Dog" || rendered == "Dog or Cat");
    assert_eq!(
        format!(
            "{}",
            display(&Ty::func(vec![int_nominal], bool_nominal), &i),
        ),
        "Fn(i64) -> Bool",
    );
}

#[test]
fn actor_reference_renders_in_the_documented_actor_form() {
    // MA2c: an actor reference renders as `Actor<T>` (docs/actors.md ·
    // "Actor IDs and references"); the ambient `sender` is the opaque
    // `Actor<_>`.
    let mut i = Interner::new();
    let counter_name = i.intern("Counter");
    let counter_id = i.alloc_actor(ActorData {
        name: counter_name,
        span: Span::new(FileId(0), BytePos(10), BytePos(17)),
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
    let f = Ty::func(vec![int()], str_ty());
    assert_eq!(
        f,
        Ty::Fn {
            params: vec![int()],
            ret: Box::new(str_ty()),
        }
    );
}
