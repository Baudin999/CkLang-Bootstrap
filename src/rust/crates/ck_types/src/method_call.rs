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
use ck_hir::{ExprId, ImplId, Interner, Symbol, TraitId};
use ck_span::Span;

use crate::check::Walker;
use crate::coherence::ProjectCoherenceTable;
use crate::diag::{e0702, e0720, e0728, e0729};
use crate::predicate::{Predicate, PredicateBound};
use crate::trait_methods::{TraitMethodSig, TraitMethodTable};
use crate::{Ty, TypeVarId, assignable};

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
    // MA2c: `target.send(msg)` on an actor reference is the actor model's one
    // built-in call site, not trait sugar — divert before the trait tables
    // are consulted. Any *other* method on an actor reference falls through
    // to the ordinary resolution (and honestly E0728s: no trait is
    // implemented for an actor reference).
    if let Ty::Actor(target) = &recv_ty
        && cx.interner.resolve(method) == crate::actor_send::SEND_METHOD
    {
        return crate::actor_send::synth_actor_send(cx, *target, method_span, args);
    }
    // Synthesize every explicit argument **once**, here — the resolver needs the
    // argument types to project the trait's input positions (the operand-pair
    // key, `plan_traits §1a`), and the leading-argument E0702 check reads the
    // same synthesized types (no second synth, which would double-emit an
    // argument's own diagnostics). A non-resolved outcome needs no further work:
    // the arguments are already synthesized for side-table totality.
    let arg_tys: Vec<Ty> = args.iter().map(|arg| cx.synth(*arg)).collect();
    let resolution = resolve_method_call(
        &recv_ty,
        method,
        args.len() + 1,
        &arg_tys,
        cx.coherence,
        cx.trait_methods,
        cx.caller_predicates,
    );
    // On a clean resolution the leading arguments map (data-last) to the method's
    // leading parameters: check each already-synthesized type against its
    // parameter (E0702). The leading-arg info is pulled out before
    // `apply_resolution` consumes the resolution.
    if let MethodResolution::Resolved {
        params,
        arg_secondary,
        ..
    } = &resolution
    {
        check_arg_types(cx, args, &arg_tys, params, *arg_secondary);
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
    let arg_tys: Vec<Ty> = args.iter().map(|arg| cx.synth(*arg)).collect();
    check_arg_types(cx, args, &arg_tys, params, secondary);
}

/// Check each **already-synthesized** argument type against its positional
/// parameter, pushing **E0702** per mismatch (the pure half of
/// [`check_arg_assignability`], with the synth already done). Used by
/// [`synth_method_call`], which synthesizes each argument exactly once — both to
/// project the coherence input-position key and to check it here — so the
/// argument's own diagnostics are never double-emitted.
pub(crate) fn check_arg_types(
    cx: &mut Walker<'_>,
    args: &[ExprId],
    arg_tys: &[Ty],
    params: &[Ty],
    secondary: Span,
) {
    for (idx, arg) in args.iter().enumerate() {
        let Some(synth) = arg_tys.get(idx) else {
            continue;
        };
        if let Some(param) = params.get(idx)
            && !assignable(synth, param)
        {
            // TY8 caller-must-consume: a `T or E…` argument narrowed to a member
            // routes to E0723 (match-it-first); any other mismatch is E0702.
            cx.diagnostics.push(crate::diag::arg_mismatch(
                synth,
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
/// The chosen trait plus the name reconstruct the root-form call; the
/// [`impl_id`](Self::impl_id) pins the **concrete impl** the operand types
/// select (T-1b), the bridge the driver crosses to the method's minted `FnId`
/// so lowering emits a direct `Call` (not a name-keyed dispatch).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ResolvedMethod {
    /// The trait the call dispatches through (the `Tr` in `Tr::method`).
    pub trait_id: TraitId,
    /// The method's interned name (`method` in `Tr::method`).
    pub method: Symbol,
    /// The concrete `impl` the operand types select ([`ProjectCoherenceTable::impl_of`]
    /// over the call's input positions), or `None` when the receiver is a
    /// symbolic `where`-bound `Var` (no concrete impl at this site) or no row
    /// exists. The driver reads `(impl_id, method) → FnId` off the interner to
    /// rewrite the call to a direct `Call(Ref(Item(Fn)))`.
    pub impl_id: Option<ImplId>,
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
        MethodResolution::Resolved {
            trait_id,
            impl_id,
            ret,
            ..
        } => MethodOutcome {
            ty: ret,
            resolved: Some(ResolvedMethod {
                trait_id,
                method,
                impl_id,
            }),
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
        /// The concrete `impl` the operand types selected (T-1b) — `None` for a
        /// symbolic `where`-bound receiver (no concrete impl) or a missing row.
        impl_id: Option<ImplId>,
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

/// The head [`TypeId`]s filling a candidate trait's **input positions**, in
/// trait-parameter order, projected from the call's `operands` (`plan_traits
/// §1a`, `plan_coherence §1`). `operands` are data-last — `[args…, receiver]`,
/// aligned to `sig.params` — so the operand at the param slot holding a trait
/// type parameter *is* the concrete type filling it. An output-only parameter
/// (no bare-`Var` param slot — `U` in `Convert<T, U>`) contributes nothing; a
/// non-nominal operand (a `Var`, a union) has no head and drops out. This is the
/// key the coherence table was populated under, so a binary-op call carries its
/// operand pair and a one-input dot-call (`x.lt(y)`) carries its single subject.
fn input_key_ids(sig: &TraitMethodSig, operands: &[Ty]) -> Vec<ck_hir::TypeId> {
    sig.type_param_vars
        .iter()
        .filter_map(|&var| {
            let slot = sig
                .params
                .iter()
                .position(|p| matches!(p, Ty::Var(v) if *v == var))?;
            match operands.get(slot) {
                Some(Ty::Nominal { id, .. }) => Some(*id),
                _ => None,
            }
        })
        .collect()
}

/// Build the positional type-parameter substitution for one candidate trait:
/// each of the trait's type-parameter vars (`[T, U]` for `Convert<T, U>`) mapped
/// to a concrete type. The **primary** (first) var binds to the receiver type
/// itself; the **rest** bind to the chosen `impl`'s remaining type arguments
/// (`impl Convert<Celsius, Fahrenheit>` → `U = Fahrenheit`), looked up by the
/// input-position key the call's `operands` project (`input_key_ids`). For a
/// symbolic [`Ty::Var`] receiver (the `where T is Trait` path) there is no `impl`
/// and the bound carries no type arguments, so only the primary binds and any
/// further vars fail soft to [`Ty::Unknown`]. Scales to N parameters: the
/// strict-orphan rule (one `impl` per `(Trait, TypeArity)`) makes every
/// non-primary parameter uniquely determined by that one impl, so no turbofish is
/// needed.
fn receiver_subst(
    recv_ty: &Ty,
    trait_id: TraitId,
    sig: &TraitMethodSig,
    operands: &[Ty],
    coherence: &ProjectCoherenceTable,
) -> Vec<(TypeVarId, Ty)> {
    let key_ids = input_key_ids(sig, operands);
    let impl_args: &[Ty] = match recv_ty {
        Ty::Nominal { .. } => coherence.type_args_for(trait_id, &key_ids),
        _ => &[],
    };
    sig.type_param_vars
        .iter()
        .enumerate()
        .map(|(i, &var)| {
            // The PRIMARY var binds to the operand filling its own parameter slot
            // — the receiver for a data-last sugar call (`x.show()`, primary var on
            // the last/receiver param), the first operand for an `Op<A, B, R>` call
            // (`Add<i8, f32, f32>::add(a, b)`, primary var A on the first param); a
            // symbolic (where-bound) receiver with no such operand falls back to
            // `recv_ty`. Non-primary vars bind to the chosen impl's matching arg.
            // Positional and shape-generic — never a trait name.
            let bind = if i == 0 {
                sig.params
                    .iter()
                    .position(|p| matches!(p, Ty::Var(v) if *v == var))
                    .and_then(|slot| operands.get(slot).cloned())
                    .unwrap_or_else(|| recv_ty.clone())
            } else {
                impl_args.get(i).cloned().unwrap_or(Ty::Unknown)
            };
            (var, bind)
        })
        .collect()
}

/// Resolve `receiver.name(args…)` from the already-synthesized receiver type and
/// the already-synthesized explicit-argument types `arg_tys` (in call order).
/// `arity` is `args.len() + 1` — the receiver occupies the final parameter slot.
/// The operand list threaded to the coherence lookup is data-last:
/// `[arg_tys…, recv_ty]`, so a binary-op call carries its operand pair
/// (`plan_traits §1a`) and a one-input dot-call its single subject.
pub(crate) fn resolve_method_call(
    recv_ty: &Ty,
    name: Symbol,
    arity: usize,
    arg_tys: &[Ty],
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

    // Data-last operand list, aligned to a method's parameter order: the explicit
    // arguments then the receiver. The coherence lookup projects the trait's
    // input positions out of this (`input_key_ids`).
    let operands: Vec<Ty> = arg_tys
        .iter()
        .cloned()
        .chain(std::iter::once(recv_ty.clone()))
        .collect();

    let matches: Vec<Candidate> = candidate_traits
        .into_iter()
        .filter_map(|trait_id| {
            trait_methods.lookup(trait_id, name, arity).map(|sig| {
                // Bind *every* trait type parameter, in declaration order:
                // the primary (first) to the receiver type, the rest to the
                // chosen impl's matching type arguments. A method declared
                // `(t: T) -> U` under `impl Convert<Celsius, Fahrenheit>` thus
                // takes `Celsius` and returns `Fahrenheit`, both concrete rather
                // than the fail-soft `Unknown`. A position naming no type
                // parameter (`-> String`, `s: String`) has no `Var` to rewrite.
                let subst_map = receiver_subst(recv_ty, trait_id, sig, &operands, coherence);
                let subst = |t: &Ty| crate::instantiate::subst_vars(t, &subst_map);
                // T-1b: the concrete impl the operand types select (the SAME
                // input-position key `receiver_subst` binds through); a symbolic
                // `Var` receiver has no impl (its `impl_of` misses).
                let impl_id = match recv_ty {
                    Ty::Nominal { .. } => {
                        coherence.impl_for_inputs(trait_id, &input_key_ids(sig, &operands))
                    }
                    _ => None,
                };
                // Data-last: the receiver binds the *final* parameter; the
                // leading parameters are the call's explicit arguments.
                Candidate {
                    trait_id,
                    impl_id,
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
                impl_id: c.impl_id,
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
    /// The concrete `impl` the operand types select (T-1b) — probed once here,
    /// off the same input-position key `receiver_subst` binds non-primary
    /// parameters through. `None` for a symbolic `where`-bound receiver.
    impl_id: Option<ImplId>,
    expected_recv: Ty,
    recv_param_span: Span,
    params: Vec<Ty>,
    name_span: Span,
    ret: Ty,
}
