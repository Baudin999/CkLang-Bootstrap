//! Method-call sugar resolution — `TY5`'s core.
//!
//! The body walker ([`crate::check`]) synthesizes a [`MethodCall`]'s receiver,
//! then hands the receiver type here to pick the trait the call sugars to. Pure
//! lookup over the project-global tables (no mutation, no diagnostics — the
//! walker emits them from the returned [`MethodResolution`]), split out of the
//! walker so [`crate::check`] stays under the R3 file-line cap.
//!
//! The three-step rewrite ([traits-and-dispatch · Method-call
//! sugar](../../../../docs/impl/type-system/traits-and-dispatch.md)):
//! 1. the receiver's type `TR` is already synthesized (the walker passes it in);
//! 2. find every trait `Tr` such that `Tr` is implemented for `TR` **and**
//!    declares a method named `name` with `args.len() + 1` parameters;
//! 3. **exactly one** → [`MethodResolution::Resolved`] (the walker records the
//!    chosen `(Tr, name)` and the method's return type); **zero** →
//!    [`MethodResolution::NotFound`] (**E0728**); **more than one** →
//!    [`MethodResolution::Ambiguous`] (**E0729**).
//!
//! The candidate **source** depends on the receiver shape: a concrete
//! [`Ty::Nominal`] reads the [coherence table](crate::ProjectCoherenceTable);
//! a [`Ty::Var`] under a `where T is Trait` bound reads the enclosing fn's
//! `where`-predicates (mirroring [`crate::field_access`]'s two cases). A
//! fail-soft [`Ty::Unknown`] receiver short-circuits with no diagnostic; a
//! [`Ty::Nothing`] receiver is structurally dead code (**E0720**).

use ck_diag::Diagnostic;
use ck_hir::{ExprId, Interner, Symbol, TraitId};
use ck_span::Span;

use crate::Ty;
use crate::check::Walker;
use crate::coherence::ProjectCoherenceTable;
use crate::diag::{e0720, e0728, e0729};
use crate::predicate::{Predicate, PredicateBound};
use crate::trait_methods::TraitMethodTable;

/// Type a `receiver.method(args…)` call (`TY5`) and update the walker's
/// side-tables. Synthesizes the receiver (for the candidate set) and every
/// argument (for side-table totality), resolves the method against the
/// trait-method / coherence tables, then routes the [`MethodOutcome`]: a
/// resolved call records its `(trait, method)` and types as the method's
/// return; a zero / many / dead-`Nothing` outcome pushes **E0728** / **E0729**
/// / **E0720** and types `Unknown`. A free function over `&mut Walker` (rather
/// than a `Walker` method) so the body walker file stays under the R3 cap.
pub(crate) fn synth_method_call(
    cx: &mut Walker<'_>,
    call_id: ExprId,
    receiver: ExprId,
    method: Symbol,
    method_span: Span,
    args: &[ExprId],
) -> Ty {
    let recv_ty = cx.synth(receiver);
    // Synth every argument so the side-table stays total regardless of how
    // resolution lands (no expected-type to check against until the chosen
    // method's parameter list is consulted — deferred with the receiver-self
    // assignability check, see TY5 "deferred").
    for arg in args {
        cx.synth(*arg);
    }
    let resolution = resolve_method_call(
        &recv_ty,
        method,
        args.len() + 1,
        cx.coherence,
        cx.trait_methods,
        cx.caller_predicates,
    );
    let outcome = apply_resolution(resolution, method, method_span, &recv_ty, cx.interner);
    if let Some(resolved) = outcome.resolved {
        cx.results.resolved_method.insert(call_id, resolved);
    }
    if let Some(diagnostic) = outcome.diagnostic {
        cx.diagnostics.push(diagnostic);
    }
    outcome.ty
}

/// The `(trait, method)` a `TY5` method-call resolved to — the canonical
/// `Tr::method(receiver, …)` form, recorded against the `MethodCall`'s
/// [`ExprId`](ck_hir::ExprId) in [`TypeckResults::resolved_method`](crate::TypeckResults).
/// Trait method signatures carry no [`FnId`](ck_hir::FnId) in v0 (only `impl`
/// bodies do), so the method is identified by its interned name; the chosen
/// trait plus the name reconstruct the root-form call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ResolvedMethod {
    /// The trait the call dispatches through (the `Tr` in `Tr::method`).
    pub trait_id: TraitId,
    /// The method's interned name (`method` in `Tr::method`).
    pub method: Symbol,
}

/// What the walker does with one resolved method call: the call's result type,
/// the `(trait, method)` to record if it resolved, and the diagnostic to emit
/// if it did not. Keeps the diagnostic construction (and its `diag` / interner
/// dependencies) out of the body walker, which only routes the three fields
/// into its side-tables.
pub(crate) struct MethodOutcome {
    /// The call's result type — the method's return on success, else the
    /// fail-soft [`Ty::Unknown`].
    pub ty: Ty,
    /// The resolution to record in `resolved_method`, or `None` when the call
    /// did not resolve to exactly one trait.
    pub resolved: Option<ResolvedMethod>,
    /// The diagnostic to push, or `None` for a clean resolution / a fail-soft
    /// `Unknown` receiver.
    pub diagnostic: Option<Diagnostic>,
}

/// Turn a [`MethodResolution`] into the three side-table effects the walker
/// applies. The diagnostic builders (and the candidate-trait name rendering)
/// live here so [`crate::check`] stays a thin router under the R3 file cap.
pub(crate) fn apply_resolution(
    resolution: MethodResolution,
    method: Symbol,
    method_span: Span,
    recv_ty: &Ty,
    interner: &Interner,
) -> MethodOutcome {
    let unknown = |diagnostic| MethodOutcome {
        ty: Ty::Unknown,
        resolved: None,
        diagnostic,
    };
    match resolution {
        MethodResolution::Resolved { trait_id, ret } => MethodOutcome {
            ty: ret,
            resolved: Some(ResolvedMethod { trait_id, method }),
            diagnostic: None,
        },
        MethodResolution::Skip => unknown(None),
        MethodResolution::NothingReceiver => {
            let name = interner.resolve(method);
            unknown(Some(e0720(name, method_span)))
        }
        MethodResolution::NotFound => {
            let name = interner.resolve(method).to_owned();
            unknown(Some(e0728(&name, recv_ty, method_span, interner)))
        }
        MethodResolution::Ambiguous(traits) => {
            let name = interner.resolve(method).to_owned();
            let mut candidates: Vec<String> = traits
                .iter()
                .map(|t| interner.resolve(interner.trait_data(*t).name).to_owned())
                .collect();
            // `traits_for` reads HashMap keys in unspecified order; sort so the
            // rendered candidate list (and its golden) is deterministic.
            candidates.sort();
            unknown(Some(e0729(&name, &candidates, method_span)))
        }
    }
}

/// The outcome of resolving one `r.f(args…)` call. The walker turns each
/// non-`Resolved` variant into its diagnostic and a fail-soft `Unknown` result.
pub(crate) enum MethodResolution {
    /// Exactly one candidate trait. The call sugars to `Tr::f(r, args…)`; the
    /// walker records `(trait_id, name)` in the `resolved_method` side-table and
    /// types the call as `ret`.
    Resolved {
        /// The chosen trait — the `Tr` in the canonical `Tr::f(r)` form.
        trait_id: TraitId,
        /// The method's declared return type — the call's result type.
        ret: Ty,
    },
    /// The receiver synthesized to [`Ty::Unknown`]: an upstream error already
    /// fired, so resolve silently to `Unknown` (no doubled diagnostic).
    Skip,
    /// The receiver synthesized to [`Ty::Nothing`]: a method call on an
    /// expression that terminates the actor's stack is dead code (**E0720**).
    NothingReceiver,
    /// No trait implemented for the receiver declares this method at this arity
    /// (**E0728**).
    NotFound,
    /// More than one trait implemented for the receiver declares this method at
    /// this arity (**E0729**); carries the candidates for the diagnostic.
    Ambiguous(Vec<TraitId>),
}

/// Resolve `receiver.name(args…)` from the already-synthesized receiver type.
/// `arity` is `args.len() + 1` — the receiver occupies the first parameter slot.
pub(crate) fn resolve_method_call(
    recv_ty: &Ty,
    name: Symbol,
    arity: usize,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    caller_predicates: &[Predicate],
) -> MethodResolution {
    let candidate_traits = match recv_ty {
        Ty::Unknown => return MethodResolution::Skip,
        Ty::Nothing => return MethodResolution::NothingReceiver,
        // A concrete nominal reads the coherence table: every trait with a row
        // for this type that also declares the method at this arity.
        Ty::Nominal { id, .. } => coherence.traits_for(*id),
        // A symbolic receiver reads the enclosing fn's `where`-bounds: the trait
        // set is exactly the bounds on this `Var` (the `x.show()` under
        // `where T is Show` case).
        Ty::Var(var) => caller_predicates
            .iter()
            .filter(|p| p.var == *var)
            .filter_map(|p| match p.bound {
                PredicateBound::Trait(trait_id) => Some(trait_id),
                PredicateBound::Concrete(_) | PredicateBound::Stub(_) => None,
            })
            .collect(),
        // A union, function, primitive, `Unit`, `EmptyString`, … implements no
        // user trait in v0 (primitives satisfy only the language-defined
        // field-less `Equals` / `Hash`), so no method candidates exist.
        _ => Vec::new(),
    };

    let mut matches: Vec<(TraitId, Ty)> = candidate_traits
        .into_iter()
        .filter_map(|trait_id| {
            trait_methods.lookup(trait_id, name, arity).map(|sig| {
                // Bind the trait's primary type parameter to the receiver type:
                // a method declared `-> T` returns the receiver's own type, so
                // `c.duplicate()` on a `Cat` types `Cat`, not the fail-soft
                // `Unknown` (TY5's return-type-parameter substitution). A return
                // naming no type parameter (`-> String`) has no `Var` to rewrite.
                let ret = match sig.primary_var {
                    Some(var) => crate::instantiate::subst_var(&sig.ret, var, recv_ty),
                    None => sig.ret.clone(),
                };
                (trait_id, ret)
            })
        })
        .collect();

    match matches.len() {
        0 => MethodResolution::NotFound,
        1 => {
            let (trait_id, ret) = matches.pop().expect("len checked == 1");
            MethodResolution::Resolved { trait_id, ret }
        }
        _ => MethodResolution::Ambiguous(matches.into_iter().map(|(t, _)| t).collect()),
    }
}
