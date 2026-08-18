//! Unit tests for the method-call resolver ([`super`]) — the impl
//! instantiation a resolved call records.
//!
//! Split from `method_call.rs` to hold that module under its R3 file-LoC
//! cap (the `coherence` / `coherence_tests` pattern); the tests reach the
//! module-private `build_candidate` / `Candidate` through `super::` exactly
//! as when they lived inline.

use super::*;
use crate::const_eval::ConstEvalBodies;
use crate::trait_methods::TraitMethodTable;
use ck_hir::{ImplData, TraitData, TypeData};
use ck_span::{BytePos, FileId, Span};

fn span() -> Span {
    Span::new(FileId(0), BytePos(0), BytePos(0))
}

fn alloc_ty(interner: &mut Interner, name: &str) -> ck_hir::TypeId {
    let name = interner.intern(name);
    interner.alloc_type(TypeData { name, span: span() })
}

/// The impl instantiation a resolved call records is the SAME substitution
/// that types the call — including the **output-only** trait parameter,
/// which no operand supplies and which `capture_and_subst` binds from the
/// impl head (`impl Convert<Celsius, Fahrenheit>` ⇒ `U = Fahrenheit`).
///
/// This is the claim slice 4 rests on: the concrete head args exist at the
/// recording point, output position included. The size-generic form of the
/// same binding (`impl Concat<String<sa>, String<sb>, String<sa + sb>>` ⇒
/// `String<6>`) runs through the identical branch, with
/// `subst_and_eval_ty` folding the arithmetic — and the *value* of that
/// fold is already gated end-to-end by `tests/sizes_pin`, where those
/// computed widths are what the corpus reports.
#[test]
fn a_recorded_instantiation_carries_the_output_only_head_arg() {
    let mut interner = Interner::new();
    let trait_name = interner.intern("Convert");
    let convert = interner.alloc_trait(TraitData {
        name: trait_name,
        span: span(),
    });
    let celsius = alloc_ty(&mut interner, "Celsius");
    let fahrenheit = alloc_ty(&mut interner, "Fahrenheit");
    let (celsius_ty, fahrenheit_ty) = (
        Ty::nominal(celsius, Vec::new()),
        Ty::nominal(fahrenheit, Vec::new()),
    );

    let impl_id = interner.alloc_impl(ImplData {
        trait_id: convert,
        ty: celsius,
        span: span(),
    });
    let mut coherence = ProjectCoherenceTable::new();
    coherence.insert_for_test(
        convert,
        &[celsius],
        impl_id,
        vec![celsius_ty.clone(), fahrenheit_ty.clone()],
    );

    // `trait Convert<T, U> { fn into(t: T) -> U }` — one input position (the
    // receiver, data-last) and one output-only parameter.
    let (t, u) = (TypeVarId(0), TypeVarId(1));
    let sig = TraitMethodSig {
        name: interner.intern("into"),
        name_span: span(),
        params: vec![Ty::Var(t)],
        ret: Ty::Var(u),
        primary_var: Some(t),
        type_param_vars: vec![t, u],
        recv_param_span: span(),
    };

    let trait_methods = TraitMethodTable::default();
    let bodies = ConstEvalBodies::new();
    let ev = ConstEvalCtx {
        coherence: &coherence,
        trait_methods: &trait_methods,
        interner: &interner,
        bodies: &bodies,
    };
    let candidate = build_candidate(
        &celsius_ty,
        convert,
        &sig,
        std::slice::from_ref(&celsius_ty),
        &coherence,
        &ev,
        span(),
    );

    assert_eq!(
        candidate.head_args,
        vec![celsius_ty, fahrenheit_ty.clone()],
        "the instantiation records both head args in declaration order"
    );
    assert_eq!(
        candidate.ret, fahrenheit_ty,
        "and it is the same binding the call is typed with"
    );
}
