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

use crate::check::Walker;
use crate::coherence::ProjectCoherenceTable;
use crate::diag::{e0702, e0720, e0728, e0729};
use crate::predicate::{Predicate, PredicateBound};
use crate::trait_methods::TraitMethodTable;
use crate::{Ty, assignable};

/// Type a `receiver.method(args…)` call (`TY5`) and update the walker's
/// side-tables. Synthesizes the receiver (for the candidate set), resolves the
/// method against the trait-method / coherence tables, then routes the
/// [`MethodOutcome`]: a resolved call records its `(trait, method)`, checks the
/// leading arguments against the method's leading parameters (data-last; E0702),
/// and types as the method's return; a zero / many / dead-`Nothing` outcome
/// pushes **E0728** / **E0729** / **E0720**, synthesizes every argument for
/// side-table totality, and types `Unknown`. A free function over `&mut Walker`
/// (rather than a `Walker` method) so the body walker file stays under the R3 cap.
pub(crate) fn synth_method_call(
    cx: &mut Walker<'_>,
    call_id: ExprId,
    receiver: ExprId,
    method: Symbol,
    method_span: Span,
    args: &[ExprId],
) -> Ty {
    let recv_ty = cx.synth(receiver);
    let resolution = resolve_method_call(
        &recv_ty,
        method,
        args.len() + 1,
        cx.coherence,
        cx.trait_methods,
        cx.caller_predicates,
    );
    // On a clean resolution the leading arguments map (data-last) to the method's
    // leading parameters: synth-and-check each against its parameter via the
    // *same* helper ordinary calls use (E0702). For any non-resolved outcome,
    // still synth every argument so the side-table stays total (no check — the
    // resolution diagnostic already covers the call). The leading-arg info is
    // pulled out before `apply_resolution` consumes the resolution.
    let leading = match &resolution {
        MethodResolution::Resolved {
            params,
            arg_secondary,
            ..
        } => Some((params.clone(), *arg_secondary)),
        _ => None,
    };
    match leading {
        Some((params, secondary)) => check_arg_assignability(cx, args, &params, secondary),
        None => {
            for arg in args {
                cx.synth(*arg);
            }
        }
    }
    let outcome = apply_resolution(resolution, method, method_span, &recv_ty, cx.interner);
    if let Some(resolved) = outcome.resolved {
        cx.results.resolved_method.insert(call_id, resolved);
    }
    if let Some(diagnostic) = outcome.diagnostic {
        cx.diagnostics.push(diagnostic);
    }
    outcome.ty
}

/// Synthesize each argument and check it against its positional parameter type,
/// pushing **E0702** per mismatch with `secondary` as the single "parameter
/// declared here" anchor (the callee's binding site for ordinary calls, the
/// method-name declaration for method-call sugar). Shared by
/// [`crate::check::Walker::synth_call`] and [`synth_method_call`]: method-call
/// sugar *is* the canonical call form, so its leading arguments (data-last)
/// check through the very same path. Arguments past `params` (never the case for
/// an arity-matched call) are still synthesized for side-table totality but
/// unchecked. A free function over `&mut Walker` so the body-walker file stays
/// under the R3 line cap.
pub(crate) fn check_arg_assignability(
    cx: &mut Walker<'_>,
    args: &[ExprId],
    params: &[Ty],
    secondary: Span,
) {
    for (idx, arg) in args.iter().enumerate() {
        let synth = cx.synth(*arg);
        if let Some(param) = params.get(idx)
            && !assignable(&synth, param)
        {
            cx.diagnostics.push(e0702(
                &synth,
                param,
                cx.body.expr(*arg).span,
                secondary,
                cx.interner,
            ));
        }
    }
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
        MethodResolution::Resolved { trait_id, ret, .. } => MethodOutcome {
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
        MethodResolution::ReceiverMismatch {
            expected,
            param_span,
        } => unknown(Some(e0702(
            recv_ty,
            &expected,
            method_span,
            param_span,
            interner,
        ))),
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
    /// Exactly one candidate trait. The call sugars to `Tr::f(args…, r)`
    /// (data-last); the walker records `(trait_id, name)` in the
    /// `resolved_method` side-table, checks the leading arguments against
    /// `params`, and types the call as `ret`.
    Resolved {
        /// The chosen trait — the `Tr` in the canonical `Tr::f(args…, r)` form.
        trait_id: TraitId,
        /// The full substituted parameter list. The leading entries
        /// (`params[..args.len()]`) are checked against the call's explicit
        /// arguments (E0702); the final entry is the already-checked receiver.
        params: Vec<Ty>,
        /// The method-name span — the "parameter declared here" anchor for a
        /// leading-argument E0702 (mirroring the callee-def span ordinary calls
        /// use as a single secondary for every argument).
        arg_secondary: Span,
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
    /// A trait declares this method at this arity, but the receiver's type is
    /// not assignable to the method's *final* (receiver) parameter (**E0702**) —
    /// e.g. `someCat.count("x")` against `fn count(label: String, n: Int)`.
    /// Carries the expected parameter type and its declaration span for the
    /// diagnostic.
    ReceiverMismatch {
        /// The final parameter's type the receiver failed to satisfy (with the
        /// trait's primary type parameter already substituted).
        expected: Ty,
        /// The receiver parameter's source span — the E0702 secondary label.
        param_span: Span,
    },
    /// More than one trait implemented for the receiver declares this method at
    /// this arity (**E0729**); carries the candidates for the diagnostic.
    Ambiguous(Vec<TraitId>),
}

/// Resolve `receiver.name(args…)` from the already-synthesized receiver type.
/// `arity` is `args.len() + 1` — the receiver occupies the final parameter slot.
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

    let matches: Vec<Candidate> = candidate_traits
        .into_iter()
        .filter_map(|trait_id| {
            trait_methods.lookup(trait_id, name, arity).map(|sig| {
                // Bind the trait's primary type parameter to the receiver type
                // in the receiver-parameter slot, the leading argument slots, and
                // the return type: a method declared `(t: T) -> T` takes and
                // returns the receiver's own type, so `c.duplicate()` on a `Cat`
                // expects / yields `Cat`, not the fail-soft `Unknown`. A position
                // naming no type parameter (`-> String`, `s: String`) has no
                // `Var` to rewrite.
                let subst = |t: &Ty| match sig.primary_var {
                    Some(var) => crate::instantiate::subst_var(t, var, recv_ty),
                    None => t.clone(),
                };
                // Data-last: the receiver binds the *final* parameter; the
                // leading parameters are the call's explicit arguments.
                Candidate {
                    trait_id,
                    expected_recv: sig.params.last().map_or(Ty::Unknown, &subst),
                    recv_param_span: sig.recv_param_span,
                    params: sig.params.iter().map(&subst).collect(),
                    name_span: sig.name_span,
                    ret: subst(&sig.ret),
                }
            })
        })
        .collect();

    select_candidate(matches, recv_ty)
}

/// Pick the resolution from the name+arity matches by the **receiver-as-final-argument**
/// rule (data-last): a candidate whose *final* parameter does not accept the
/// receiver's type is not callable as `r.f(…)` (the `someCat.count("x")` against
/// `fn count(label: String, n: Int)` case). Partitioning on that check first
/// means a wrong receiver neither resolves nor causes a spurious ambiguity:
/// exactly one accepting → resolved; many → **E0729**; none, but a match was
/// rejected only on the receiver → **E0702**; no match at all → **E0728**.
fn select_candidate(matches: Vec<Candidate>, recv_ty: &Ty) -> MethodResolution {
    let (mut accepting, rejected): (Vec<Candidate>, Vec<Candidate>) = matches
        .into_iter()
        .partition(|c| assignable(recv_ty, &c.expected_recv));

    match accepting.len() {
        1 => {
            let c = accepting.pop().expect("len checked == 1");
            MethodResolution::Resolved {
                trait_id: c.trait_id,
                params: c.params,
                arg_secondary: c.name_span,
                ret: c.ret,
            }
        }
        // Deterministic pick by `TraitId` so the E0702 message is stable.
        0 => match rejected.into_iter().min_by_key(|c| c.trait_id) {
            Some(c) => MethodResolution::ReceiverMismatch {
                expected: c.expected_recv,
                param_span: c.recv_param_span,
            },
            None => MethodResolution::NotFound,
        },
        _ => MethodResolution::Ambiguous(accepting.into_iter().map(|c| c.trait_id).collect()),
    }
}

/// One name+arity-matched method, with the trait's primary type parameter
/// already substituted by the receiver type: the receiver-parameter slot to
/// check the receiver against (the *last* parameter, data-last), its span for
/// the E0702 secondary, the full substituted parameter list (the leading entries
/// are the call's explicit arguments to check), the method-name span (the
/// "parameter declared here" anchor for a leading-argument mismatch), and the
/// result type to record on a clean resolution.
struct Candidate {
    trait_id: TraitId,
    expected_recv: Ty,
    recv_param_span: Span,
    params: Vec<Ty>,
    name_span: Span,
    ret: Ty,
}
