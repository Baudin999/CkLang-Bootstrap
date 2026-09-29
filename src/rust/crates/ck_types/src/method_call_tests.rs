//! Unit tests for the method-call resolver ([`super`]) — what a resolved call
//! binds an impl head to.
//!
//! Split from `method_call.rs` to hold that module under its R3 file-LoC
//! cap (the `coherence` / `coherence_tests` pattern); the tests reach the
//! module-private `build_candidate` / `Candidate` through `super::` exactly
//! as when they lived inline.

use super::*;
use crate::coherence::ImplHead;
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

/// An **output-only** trait parameter, which no operand supplies, types the
/// call from the impl head (`impl Convert<Celsius, Fahrenheit>` ⇒ `U =
/// Fahrenheit`). A head with no binders gives the dispatch no arguments.
#[test]
fn an_output_only_parameter_types_the_call_from_the_head() {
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
        ImplHead {
            args: vec![celsius_ty.clone(), fahrenheit_ty.clone()],
            binders: Vec::new(),
        },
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
        own_binders: Vec::new(),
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
    assert_eq!(candidate.ret, fahrenheit_ty);
    assert!(
        candidate.impl_args.is_empty(),
        "a concrete head binds nothing"
    );
}

/// An element-generic head (`impl<T> Holder<Box<T>, T>`, R10) binds `T` from
/// the operand under it, `Box<Int>`, and the output position `T` types the
/// call with the same binding. The head's variable is its own: it is matched by
/// structure against the operand, and its number never meets the caller's.
#[test]
fn an_impl_binder_is_read_off_the_operand_under_it() {
    let mut interner = Interner::new();
    let trait_name = interner.intern("Holder");
    let holder = interner.alloc_trait(TraitData {
        name: trait_name,
        span: span(),
    });
    let boxed = alloc_ty(&mut interner, "Box");
    let int = alloc_ty(&mut interner, "Int");
    let int_ty = Ty::nominal(int, Vec::new());
    let impl_id = interner.alloc_impl(ImplData {
        trait_id: holder,
        ty: boxed,
        span: span(),
    });
    let head_t = TypeVarId(0);
    let t_name = interner.intern("T");
    let mut coherence = ProjectCoherenceTable::new();
    coherence.insert_for_test(
        holder,
        &[boxed],
        impl_id,
        ImplHead {
            args: vec![Ty::nominal(boxed, vec![Ty::Var(head_t)]), Ty::Var(head_t)],
            binders: vec![crate::lift::GenericParam::ty(t_name, head_t, span())],
        },
    );

    // `trait Holder<C, T> { fn first(c: C) -> T }`, its variables numbered
    // apart from the head's on purpose.
    let (c, t) = (TypeVarId(7), TypeVarId(8));
    let sig = TraitMethodSig {
        name: interner.intern("first"),
        name_span: span(),
        params: vec![Ty::Var(c)],
        ret: Ty::Var(t),
        primary_var: Some(c),
        type_param_vars: vec![c, t],
        recv_param_span: span(),
        own_binders: Vec::new(),
    };
    let trait_methods = TraitMethodTable::default();
    let bodies = ConstEvalBodies::new();
    let ev = ConstEvalCtx {
        coherence: &coherence,
        trait_methods: &trait_methods,
        interner: &interner,
        bodies: &bodies,
    };
    let receiver = Ty::nominal(boxed, vec![int_ty.clone()]);
    let candidate = build_candidate(
        &receiver,
        holder,
        &sig,
        std::slice::from_ref(&receiver),
        &coherence,
        &ev,
        span(),
    );
    assert_eq!(candidate.impl_id, Some(impl_id));
    assert_eq!(candidate.impl_args, vec![int_ty.clone()], "T = Int");
    assert_eq!(candidate.ret, int_ty, "and the call is typed with it");
}
