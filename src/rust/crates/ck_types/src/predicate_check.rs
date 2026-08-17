//! `where`-predicate checking at a generic call site — `TY4b`'s call-site half.
//!
//! Runs after [TY3's instantiation](crate::instantiate) has closed its `Var`
//! chains: each of the callee's [`Predicate`]s is evaluated against the
//! now-concrete (or symbolic-caller-`Var`) binding of its constrained type
//! variable (`docs/impl/type-system/TY4-constraints-and-coherence.md#pass-ordering-with-ty3`).
//! There is no solver — every leaf is one decidable lookup:
//!
//! - **concrete `T`** — a trait bound is one [`ProjectCoherenceTable`] probe; a
//!   concrete-type bound is one [`assignable`] call; the comparison-trait stub
//!   fires **E0712**. An unsatisfied bound is **E0710**.
//! - **symbolic `T`** (still the caller's own type parameter) — *hypothesis
//!   discharge*: the callee atom must be present in the enclosing `where`-clause
//!   (strict atom-set containment). A failure is **E0710** whose message is the
//!   exact atom to paste at the signature.
//!
//! Lives in its own module so [`crate::check`] stays under the R3 file-line cap;
//! the call-site walker (which holds the read-only context) hands that context
//! in via [`PredicateEnv`] and the rest is pure evaluation.

use ck_diag::Diagnostic;
use ck_hir::{FnId, Interner};
use ck_span::Span;

use crate::check_util::render_ty;
use crate::coherence::{ProjectCoherenceTable, Satisfies};
use crate::diag::{e0710_concrete, e0710_discharge, e0712, e0750};
use crate::instantiate::Instantiation;
use crate::lift::GenericParam;
use crate::predicate::{Predicate, PredicateBound};
use crate::signature::FnSignature;
use crate::{Ty, TypeVarId, assignable};

/// The read-only caller-side context a predicate check reads: the coherence
/// table (the `T is Trait` leaf), the enclosing fn's own generic binders and
/// `where`-predicates (the hypothesis set for discharge), and the interner (for
/// rendering diagnostic names). Built by the body walker from its own fields.
pub(crate) struct PredicateEnv<'a> {
    pub coherence: &'a ProjectCoherenceTable,
    pub caller_generics: &'a [GenericParam],
    pub caller_predicates: &'a [Predicate],
    pub interner: &'a Interner,
}

/// Evaluate every `where`-predicate of the callee against the closed
/// instantiation. For each predicate, the constrained canonical `Var` is mapped
/// to its fresh per-call `Var` (positional in `inst.fresh`) and then to its
/// closed binding; a concrete binding is checked by lookup, a still-symbolic
/// binding (the caller's own `Var`) is discharged against the enclosing
/// `where`-clause. Unbound / `Unknown` bindings are skipped fail-soft — E0706
/// already named an unpinnable slot.
pub(crate) fn check_call_predicates(
    env: &PredicateEnv,
    sig: &FnSignature,
    inst: &Instantiation,
    fn_id: FnId,
    call_span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for pred in &sig.predicates {
        let Some(idx) = sig
            .type_params
            .iter()
            .position(|p| p.var() == Some(pred.var))
        else {
            continue;
        };
        let Some(&fresh) = inst.fresh.get(idx) else {
            continue;
        };
        // The *closed* binding, read directly so we can route on the endpoint
        // shape: `None` is unbound (E0706 already fired), a `Var` endpoint is
        // the caller's own parameter (discharge), a concrete is a lookup.
        let Some(binding) = inst.binding_of(fresh) else {
            continue;
        };
        match &binding {
            Ty::Unknown => {}
            Ty::Var(caller_var) => {
                discharge_predicate(env, pred, *caller_var, fn_id, call_span, inst, diagnostics);
            }
            concrete => eval_concrete_predicate(env, pred, concrete, call_span, inst, diagnostics),
        }
    }
}

/// Evaluate a predicate whose constrained type is **concrete**. A trait bound is
/// one coherence probe; a concrete-type bound is one `assignable` call; the
/// comparison-trait stub fires E0712. A bound that cannot be decided at this
/// concrete (a primitive against a trait, whose language-defined rows are
/// `TY4c`) is skipped fail-soft.
fn eval_concrete_predicate(
    env: &PredicateEnv,
    pred: &Predicate,
    concrete: &Ty,
    call_span: Span,
    inst: &Instantiation,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match &pred.bound {
        PredicateBound::Trait(trait_id) => {
            // `TY4c`: one three-valued probe over the whole concrete type — a
            // nominal row, a language-defined primitive row, or undecidable.
            // `Unknown` is fail-soft (a primitive against a non-language trait,
            // or a fail-soft receiver); only a decided `No` is the unsatisfied
            // bound E0710.
            match env.coherence.decide(*trait_id, concrete, env.interner) {
                Satisfies::Yes | Satisfies::Unknown => {}
                Satisfies::No => {
                    let constrained = env.interner.resolve(pred.constrained_name).to_owned();
                    let bound = render_bound(env, &pred.bound);
                    let concrete_name = render_ty(concrete, env.interner);
                    diagnostics.push(e0710_concrete(
                        &constrained,
                        &bound,
                        &concrete_name,
                        call_span,
                        pred.span,
                    ));
                }
            }
        }
        PredicateBound::Concrete(expected) => {
            // The bound was lifted with the callee's canonical `Var`s; map them
            // through this instantiation so a bound that names another type
            // parameter (`T is Foo<U>`) compares against `U`'s binding.
            let expected = inst.apply(&inst.substitute(expected));
            if assignable(concrete, &expected) {
                return;
            }
            let constrained = env.interner.resolve(pred.constrained_name).to_owned();
            let bound = render_ty(&expected, env.interner);
            let concrete_name = render_ty(concrete, env.interner);
            diagnostics.push(e0710_concrete(
                &constrained,
                &bound,
                &concrete_name,
                call_span,
                pred.span,
            ));
        }
        PredicateBound::Union(members) => {
            // Membership: the concrete `T` must be `assignable` to at least one
            // enumerated member. Each member is run through the instantiation
            // (harmless identity for Floor's all-concrete lists, correct if a
            // member ever names another type parameter). A member of none is the
            // unsatisfied union bound E0750.
            let satisfied = members.iter().any(|member| {
                let expected = inst.apply(&inst.substitute(member));
                assignable(concrete, &expected)
            });
            if !satisfied {
                let constrained = env.interner.resolve(pred.constrained_name).to_owned();
                let bound = render_bound(env, &pred.bound);
                let concrete_name = render_ty(concrete, env.interner);
                diagnostics.push(e0750(
                    &constrained,
                    &bound,
                    &concrete_name,
                    call_span,
                    pred.span,
                ));
            }
        }
        PredicateBound::Stub(_) => {
            let bound = render_bound(env, &pred.bound);
            diagnostics.push(e0712(&bound, call_span, pred.span));
        }
    }
}

/// Discharge a callee predicate whose constrained type is still the caller's own
/// type parameter `caller_var`. Succeeds iff the enclosing `where`-clause
/// carries the *same* atom (`caller_var is Bound`) — strict atom-set
/// containment, the locked discharge rule. A failure fires E0710 whose message
/// is the exact atom to add to the signature.
fn discharge_predicate(
    env: &PredicateEnv,
    pred: &Predicate,
    caller_var: TypeVarId,
    fn_id: FnId,
    call_span: Span,
    inst: &Instantiation,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // Only the enclosing fn's *own* type parameters can be discharged. A
    // symbolic endpoint that is not one is an unpinned slot E0706 already
    // named — skip fail-soft rather than emit a confusing discharge hint.
    let Some(outer_binder) = env
        .caller_generics
        .iter()
        .find(|p| p.var() == Some(caller_var))
    else {
        return;
    };
    // The bound atoms must match under the same instantiation lens the concrete
    // path uses, so a `Concrete` bound naming a type parameter compares
    // structurally against the caller's stated bound.
    let needed = normalize_bound(&pred.bound, inst);
    let discharged = env
        .caller_predicates
        .iter()
        .any(|cp| cp.var == caller_var && normalize_bound(&cp.bound, inst) == needed);
    if discharged {
        return;
    }
    let callee = env
        .interner
        .resolve(env.interner.fn_data(fn_id).name)
        .to_owned();
    let outer_var = env.interner.resolve(outer_binder.name).to_owned();
    let bound = render_bound(env, &pred.bound);
    diagnostics.push(e0710_discharge(
        &callee, &outer_var, &bound, call_span, pred.span,
    ));
}

/// A bound in a comparable form for atom-set containment: a `Concrete` bound is
/// run through the instantiation so a callee bound naming a type parameter and a
/// caller bound naming the same one compare equal; trait / stub bounds are
/// identity.
fn normalize_bound(bound: &PredicateBound, inst: &Instantiation) -> PredicateBound {
    match bound {
        PredicateBound::Concrete(ty) => PredicateBound::Concrete(inst.apply(&inst.substitute(ty))),
        PredicateBound::Union(members) => PredicateBound::Union(
            members
                .iter()
                .map(|ty| inst.apply(&inst.substitute(ty)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Render a [`PredicateBound`] for a diagnostic message — a trait's name, a
/// concrete type's display form, or the stub trait's spelling.
fn render_bound(env: &PredicateEnv, bound: &PredicateBound) -> String {
    match bound {
        PredicateBound::Trait(trait_id) => env
            .interner
            .resolve(env.interner.trait_data(*trait_id).name)
            .to_owned(),
        PredicateBound::Concrete(ty) => render_ty(ty, env.interner),
        PredicateBound::Stub(sym) => env.interner.resolve(*sym).to_owned(),
        PredicateBound::Union(members) => members
            .iter()
            .map(|ty| render_ty(ty, env.interner))
            .collect::<Vec<_>>()
            .join(" or "),
    }
}
