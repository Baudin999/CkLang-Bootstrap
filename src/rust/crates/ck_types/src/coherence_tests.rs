//! Unit tests for the project-global coherence table ([`super`]): impl-row
//! registration and probing, the non-primary type-parameter binding the
//! method-call resolver reads, and the reproducible-emit gate on
//! [`super::ProjectCoherenceTable::traits_for`]'s candidate ORDER. Split from
//! `coherence.rs` to hold that module under its R3 file-LoC cap; the tests
//! reach the module-private `rows` field through `super::` exactly as when they
//! lived inline.

use super::*;
use ck_hir::{TraitData, TypeData};
use ck_span::{BytePos, FileId, Span};

fn span() -> Span {
    Span::new(FileId(0), BytePos(0), BytePos(0))
}

/// A [`TypeArity`] input-position key from head `TypeId`s — the test-side
/// mirror of what `register_impl` builds from an impl head's input positions.
fn arity_of(ids: &[TypeId]) -> TypeArity {
    TypeArity::from_ids(ids).expect("test arity ≤ MAX_INPUT_ARITY")
}

/// One subject type implementing `width` traits — the shape
/// `traits_for(subject)` sweeps. Returns the table, the subject, and the
/// trait ids **in declaration order** (`alloc_trait` mints them densely and
/// sequentially, so declaration order IS ascending [`TraitId`]).
fn many_traits_over_one_type(width: u32) -> (ProjectCoherenceTable, TypeId, Vec<TraitId>) {
    let mut interner = Interner::new();
    let subject_name = interner.intern("Subject");
    let subject = interner.alloc_type(TypeData {
        name: subject_name,
        span: span(),
    });
    let mut table = ProjectCoherenceTable::new();
    let mut traits = Vec::new();
    for i in 0..width {
        let name = interner.intern(&format!("Tr{i}"));
        let trait_id = interner.alloc_trait(TraitData { name, span: span() });
        let impl_id = interner.alloc_impl(ImplData {
            trait_id,
            ty: subject,
            span: span(),
        });
        table.rows.insert((trait_id, arity_of(&[subject])), impl_id);
        traits.push(trait_id);
    }
    (table, subject, traits)
}

/// The **reproducible-emit gate** for [`ProjectCoherenceTable::traits_for`]
/// (owner mandate, 2026-08-10: "the binaries need to be byte comparable").
///
/// `traits_for` sweeps a `HashMap`'s keys, and its consumers read the HEAD of
/// the list it returns: `const_eval::resolve_method_impl` takes the FIRST
/// trait declaring the method at the arity, and that impl's fold result
/// **becomes a `String<N>` byte width**. Probed on the real compiler with a
/// rival `add`/arity-2 trait in the build closure: `64 + 64` folded to `128`
/// in some processes and `64 * 64 = 4096` in others, and `ckc check` on one
/// unchanged directory reported 0 errors in some runs and 5 `E0748`s in
/// others. So the order is not cosmetic — it is emitted bytes.
///
/// **Why the table is rebuilt in a loop and not compared to itself.** One
/// table has ONE `RandomState`, so a hash-order leak reproduces identically
/// on every query of it and the gate would pass while the compiler stayed
/// irreproducible — the same fake-gate trap `reproducible_emit.rs` documents.
/// `RandomState::new` bumps a thread-local key on each construction, so each
/// rebuild below gets a fresh seed: many seeds in one process, standing in
/// for many processes. Unsorted, this test fails on the first rebuild whose
/// sweep does not happen to land in ascending order.
#[test]
fn traits_for_yields_the_same_order_under_every_hasher_seed() {
    const WIDTH: u32 = 24;
    const REBUILDS: usize = 64;

    for rebuild in 0..REBUILDS {
        let (table, subject, declared) = many_traits_over_one_type(WIDTH);
        assert_eq!(
            table.traits_for(subject),
            declared,
            "rebuild {rebuild}: `traits_for` returned its candidates in a hasher-dependent \
             order — its consumers read the HEAD of this list and fold the chosen impl into \
             an emitted byte width, so the compiler is not reproducible; sort on `TraitId` \
             (a dense allocation index), never on a hash"
        );
    }
}

/// An interner carrying a `trait Equals`, a `trait Show`, and a
/// `record Cat`, plus a coherence table with `Show` implemented for `Cat`.
fn fixture() -> (Interner, ProjectCoherenceTable, TraitId, TraitId, TypeId) {
    let mut interner = Interner::new();
    let equals = interner.intern("Equals");
    let equals_id = interner.alloc_trait(TraitData {
        name: equals,
        span: span(),
    });
    let show = interner.intern("Show");
    let show_id = interner.alloc_trait(TraitData {
        name: show,
        span: span(),
    });
    let cat = interner.intern("Cat");
    let cat_id = interner.alloc_type(TypeData {
        name: cat,
        span: span(),
    });
    let mut table = ProjectCoherenceTable::new();
    let impl_id = interner.alloc_impl(ImplData {
        trait_id: show_id,
        ty: cat_id,
        span: span(),
    });
    // `Show<T>` is one-input, so `impl Show<Cat>` keys on the single subject.
    table.rows.insert((show_id, arity_of(&[cat_id])), impl_id);
    (interner, table, equals_id, show_id, cat_id)
}

#[test]
fn non_primary_type_parameter_binds_from_the_impl_arguments() {
    use crate::TypeVarId;
    use crate::method_call::{MethodResolution, resolve_method_call};
    use crate::trait_methods::{TraitMethodSig, TraitMethodTable};

    // `trait Convert<T, U> { fn into(t: T) -> U }`, `record Celsius`,
    // `record Fahrenheit`, and `impl Convert<Celsius, Fahrenheit>`. The
    // coherence row's type arguments are `[Celsius, Fahrenheit]`, keyed by
    // the implementing type `Celsius`.
    let mut interner = Interner::new();
    let convert_name = interner.intern("Convert");
    let convert = interner.alloc_trait(TraitData {
        name: convert_name,
        span: span(),
    });
    let celsius_name = interner.intern("Celsius");
    let celsius = interner.alloc_type(TypeData {
        name: celsius_name,
        span: span(),
    });
    let fahrenheit_name = interner.intern("Fahrenheit");
    let fahrenheit = interner.alloc_type(TypeData {
        name: fahrenheit_name,
        span: span(),
    });
    let into = interner.intern("into");

    // `T = Var(1)` (primary, the receiver slot), `U = Var(2)` (the return).
    let (var_t, var_u) = (TypeVarId(1), TypeVarId(2));
    let mut methods = TraitMethodTable::new();
    methods.insert_for_test(
        convert,
        TraitMethodSig {
            name: into,
            name_span: span(),
            params: vec![Ty::Var(var_t)],
            ret: Ty::Var(var_u),
            primary_var: Some(var_t),
            type_param_vars: vec![var_t, var_u],
            recv_param_span: span(),
            own_binders: Vec::new(),
        },
    );

    let mut table = ProjectCoherenceTable::new();
    let impl_id = interner.alloc_impl(ImplData {
        trait_id: convert,
        ty: celsius,
        span: span(),
    });
    // `Convert<From, To>` is one-input (`From`; `To` is output-only), so the
    // row keys on the single subject `Celsius`.
    let key = arity_of(&[celsius]);
    table.rows.insert((convert, key), impl_id);
    let fahr = Ty::nominal(fahrenheit, Vec::new());
    table.heads.insert(
        (convert, key),
        crate::coherence::ImplHead {
            args: vec![Ty::nominal(celsius, Vec::new()), fahr],
            binders: Vec::new(),
        },
    );

    // `c.into()` on a `Celsius` receiver (arity 1): the return `U` must bind
    // to the impl's second argument `Fahrenheit`, not the fail-soft `Unknown`.
    let const_eval = crate::ConstEvalBodies::new();
    let ev = crate::const_eval::ConstEvalCtx {
        coherence: &table,
        trait_methods: &methods,
        interner: &interner,
        bodies: &const_eval,
    };
    let (resolution, _) = resolve_method_call(
        &Ty::nominal(celsius, Vec::new()),
        into,
        1,
        &[],
        &table,
        &methods,
        &[],
        &ev,
        span(),
    );
    let MethodResolution::Resolved { trait_id, ret, .. } = resolution else {
        panic!("expected a resolved method, got a non-resolved outcome");
    };
    assert_eq!(trait_id, convert);
    assert_eq!(
        ret,
        Ty::nominal(fahrenheit, Vec::new()),
        "the non-primary return parameter `U` must bind to the impl's `Fahrenheit`"
    );
}

#[test]
fn decide_nominal_is_yes_with_a_row_no_without() {
    let (interner, table, equals_id, show_id, cat_id) = fixture();
    let cat = Ty::nominal(cat_id, Vec::new());
    // `Show` has a row for `Cat`; `Equals` does not — the strict-orphan rule
    // makes the absence a decided `No`, not undecidable.
    assert_eq!(table.decide(show_id, &cat, &interner), Satisfies::Yes);
    assert_eq!(table.decide(equals_id, &cat, &interner), Satisfies::No);
}

#[test]
fn decide_primitive_probes_the_table_like_any_nominal() {
    // traits T-2 (debt #4): the Rust name-keyed primitive-trait fallback is
    // DELETED. A scalar leaf is an ordinary nominal in `decide` — its trait
    // satisfaction is a coherence-row probe, nothing else.
    let (mut interner, mut table, equals_id, show_id, _) = fixture();
    crate::scalar::tests::register_test_leaves(&mut interner);
    let int = crate::scalar::default_int_ty(&interner);
    let Ty::Nominal { id: int_id, .. } = int else {
        panic!("the default int leaf is a nominal");
    };
    // With NO row in this front-end-only fixture (Prelude's `impl Equals<i8>`
    // is not linked), a leaf is a decided `No` for BOTH traits — never a
    // language-defined `Yes`, never the old fail-soft `Unknown`. The
    // strict-orphan rule makes the absence exact.
    assert_eq!(table.decide(equals_id, &int, &interner), Satisfies::No);
    assert_eq!(table.decide(show_id, &int, &interner), Satisfies::No);
    // Registering an ordinary `Equals` row over the leaf — exactly what
    // `Prelude.ck`'s `impl Equals<i8>` does — makes the SAME probe say `Yes`.
    // The leaf flows through the coherence table like any nominal; there is no
    // special case and no Rust `&[&str]` membership test.
    let impl_id = interner.alloc_impl(ImplData {
        trait_id: equals_id,
        ty: int_id,
        span: span(),
    });
    table.rows.insert((equals_id, arity_of(&[int_id])), impl_id);
    assert_eq!(table.decide(equals_id, &int, &interner), Satisfies::Yes);
}

#[test]
fn decide_non_concrete_is_unknown() {
    let (interner, table, equals_id, _, _) = fixture();
    // A union / fail-soft receiver has no single type identity to probe.
    assert_eq!(
        table.decide(equals_id, &Ty::Unknown, &interner),
        Satisfies::Unknown
    );
    assert_eq!(
        table.decide(equals_id, &Ty::Unit, &interner),
        Satisfies::Unknown
    );
}

#[test]
fn traits_for_lists_every_trait_with_a_row_and_nothing_else() {
    let (interner, table, _equals_id, show_id, cat_id) = fixture();
    // `Show` is implemented for `Cat`; nothing else is.
    assert_eq!(table.traits_for(cat_id), vec![show_id]);
    // A type with no coherence row yields an empty candidate set.
    let dog = {
        let mut i = interner;
        let dog = i.intern("Dog");
        i.alloc_type(TypeData {
            name: dog,
            span: span(),
        })
    };
    assert!(table.traits_for(dog).is_empty());
}

#[test]
fn is_derivable_names_only_equals_and_hash() {
    assert!(is_derivable("Equals"));
    assert!(is_derivable("Hash"));
    assert!(!is_derivable("Show"));
    assert!(!is_derivable("Ord"));
}
// The named-tuple seal (E0745) is exercised end-to-end in the integration
// test `tests/coherence_arity.rs` (it needs the public population path).
