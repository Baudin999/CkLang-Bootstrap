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

use crate::check::{ImplInst, Walker};
use crate::coherence::ProjectCoherenceTable;
use crate::coherence_key::{SlotKey, slot_key};
use crate::const_eval::{ConstEvalCtx, ConstEvalErr, subst_and_eval_ty};
use crate::const_value::{ConstExpr, ConstValue};
use crate::diag::{e0702, e0720, e0728, e0729, e0748, e0749};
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
    // Synthesize every explicit argument **once**, here — the resolver needs the
    // argument types to project the trait's input positions (the operand-pair
    // key, `plan_traits §1a`), and the leading-argument E0702 check reads the
    // same synthesized types (no second synth, which would double-emit an
    // argument's own diagnostics). A non-resolved outcome needs no further work:
    // the arguments are already synthesized for side-table totality.
    let arg_tys: Vec<Ty> = args.iter().map(|arg| cx.synth(*arg)).collect();
    let (resolution, capture_diag) = {
        let ev = ConstEvalCtx {
            coherence: cx.coherence,
            trait_methods: cx.trait_methods,
            interner: cx.interner,
            bodies: cx.const_eval,
        };
        resolve_method_call(
            &recv_ty,
            method,
            args.len() + 1,
            &arg_tys,
            cx.coherence,
            cx.trait_methods,
            cx.caller_predicates,
            &ev,
            method_span,
        )
    };
    // A size-fold capture diagnostic (E0748 overflow / E0749 repeated value-param
    // conflict) fires only for the selected candidate.
    if let Some(diagnostic) = capture_diag {
        cx.diagnostics.push(diagnostic);
    }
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
    // The impl instantiation, recorded beside the dispatch it came from. A set,
    // so the same `(trait, head args)` reached twice is one row.
    if let Some(inst) = outcome.inst {
        cx.results.impl_insts.insert(inst);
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
    /// The impl instantiation to record in `TypeckResults::impl_insts`, or
    /// `None` when the call did not resolve. Recording only, today: nothing
    /// reads the set, and dispatch is decided entirely by `resolved`.
    pub inst: Option<ImplInst>,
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
        inst: None,
        diagnostic,
    };
    match resolution {
        MethodResolution::Resolved {
            trait_id,
            impl_id,
            ret,
            head_args,
            ..
        } => MethodOutcome {
            ty: ret,
            resolved: Some(ResolvedMethod {
                trait_id,
                method,
                impl_id,
            }),
            inst: Some(ImplInst {
                trait_id,
                args: head_args,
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
            // `traits_for` already yields ascending `TraitId` (declaration order);
            // this second sort is by rendered NAME, so the candidate list reads
            // alphabetically rather than in declaration order.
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
        /// The impl head's type arguments this call instantiated, in the
        /// trait's declaration order — recorded in
        /// `TypeckResults::impl_insts`, read by nothing else.
        head_args: Vec<Ty>,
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

/// The [`SlotKey`]s filling a candidate trait's **input positions**, in
/// trait-parameter order, projected from the call's `operands` (`plan_traits
/// §1a`, `plan_coherence §1`). `operands` are data-last — `[args…, receiver]`,
/// aligned to `sig.params` — so the operand at the param slot holding a trait
/// type parameter *is* the concrete type filling it. Each slot carries the
/// operand's head constructor plus the concrete tags of its value arguments
/// (`Money<USD>` → head `Money` + `USD`), so a tag-discriminated call probes the
/// tag-specific row while a size call (`String<2>`, the size wildcarded) probes
/// the one generic row — the SAME key the coherence table was populated under. An
/// output-only parameter (no bare-`Var` param slot — `U` in `Convert<T, U>`)
/// contributes nothing; a non-nominal operand (a `Var`, a union) has no head and
/// drops out.
fn input_key_ids(sig: &TraitMethodSig, operands: &[Ty]) -> Vec<SlotKey> {
    sig.type_param_vars
        .iter()
        .filter_map(|&var| {
            let slot = sig
                .params
                .iter()
                .position(|p| matches!(p, Ty::Var(v) if *v == var))?;
            slot_key(operands.get(slot)?)
        })
        .collect()
}

/// Whether every one of the candidate trait's **input positions** is filled by a
/// concrete [`Ty::Nominal`] operand — i.e. the full operand-tuple coherence key
/// (`input_key_ids`) is fully determined, no position dropped. This is the guard
/// that separates a **genuine no-impl-for-the-operand-tuple** miss (`u32 + i32`
/// with `Add<u32,u32,u32>` + `Add<i32,i32,i32>` declared but no cross-sign impl:
/// every input concrete, no row → **E0728**, debt #62) from a **fail-soft** one
/// (an operand still `Unknown`/`Var` from an upstream error or a symbolic
/// context): only the former may harden a missing row into a diagnostic. When any
/// input position is non-nominal the key is under-determined and "no impl" cannot
/// be concluded — the call keeps fail-softing (no doubled diagnostic).
fn input_key_is_complete(sig: &TraitMethodSig, operands: &[Ty]) -> bool {
    sig.type_param_vars.iter().all(|&var| {
        // An output-only var (no operand-position param slot — `R` in `Add`) is
        // not a key input; it never constrains completeness.
        match sig
            .params
            .iter()
            .position(|p| matches!(p, Ty::Var(v) if *v == var))
        {
            Some(slot) => matches!(operands.get(slot), Some(Ty::Nominal { .. })),
            None => true,
        }
    })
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
/// Build the positional type-parameter substitution for one candidate trait,
/// generalizing to a **size-generic impl head** (`impl Concat<String<sa>,
/// String<sb>, String<sa + sb>>`). Two rules, driven by whether a trait var
/// appears in a method **input** position:
///
/// - an **input** var binds to the concrete **operand** filling that position
///   (`A → String<4>`, `B → String<2>`). For a concrete impl the operand equals
///   the impl's declared arg, so this strictly generalizes the old primary /
///   non-primary split (`Add<i8, f32, f32>` still binds `f32`);
/// - an **output-only** var (`R` in `Concat`, `U` in `Convert`) binds to the
///   impl's result-position arg with the captured value parameters substituted
///   and every symbolic size expression **const-evaluated** to an exact literal
///   (`String<sa + sb>` → `String<6>`). A non-value output (`Convert`'s
///   `Fahrenheit`) const-evaluates to itself.
///
/// Returns the substitution plus an optional capture diagnostic: a repeated
/// value parameter captured with two different values (homogeneous `Equals`,
/// **E0749**) or a computed size over `Size::MAX` (**E0748**). A symbolic
/// `where`-bound receiver has no impl and binds only the primary var.
fn capture_and_subst(
    recv_ty: &Ty,
    trait_id: TraitId,
    sig: &TraitMethodSig,
    operands: &[Ty],
    coherence: &ProjectCoherenceTable,
    ev: &ConstEvalCtx<'_>,
    method_span: Span,
) -> (Vec<(TypeVarId, Ty)>, Option<Diagnostic>) {
    let key_ids = input_key_ids(sig, operands);
    let impl_args: &[Ty] = match recv_ty {
        Ty::Nominal { .. } => coherence.type_args_for(trait_id, &key_ids),
        _ => &[],
    };
    // Capture: unify each operand against the impl head arg at the same input
    // position, binding the head's symbolic value parameters (`String<4>` vs
    // `String<sa>` → `sa = 4`). A parameter captured twice with different values
    // is the repeated-value-param conflict (E0749).
    let (env, conflict) = capture_env(sig, operands, impl_args);
    let mut diag: Option<Diagnostic> = conflict.map(|(param, first, second)| {
        e0749(ev.interner.resolve(param), first, second, method_span)
    });
    let subst = sig
        .type_param_vars
        .iter()
        .enumerate()
        .map(|(i, &var)| {
            let input_slot = sig
                .params
                .iter()
                .position(|p| matches!(p, Ty::Var(v) if *v == var));
            let bind = if let Some(slot) = input_slot {
                // Input var → the concrete operand filling its parameter slot.
                operands
                    .get(slot)
                    .cloned()
                    .unwrap_or_else(|| recv_ty.clone())
            } else if conflict.is_some() {
                // A conflicted capture cannot compute an exact result — fail soft.
                Ty::Unknown
            } else {
                // Output-only var → the impl's result arg, const-evaluated.
                match impl_args.get(i) {
                    Some(arg) => match subst_and_eval_ty(arg, &env, ev) {
                        Ok(ty) => ty,
                        Err(ConstEvalErr::Overflow(value)) => {
                            diag.get_or_insert_with(|| e0748(value, method_span));
                            Ty::Unknown
                        }
                        Err(_) => Ty::Unknown,
                    },
                    None => Ty::Unknown,
                }
            };
            (var, bind)
        })
        .collect();
    (subst, diag)
}

/// The captured value-parameter bindings (`sa → 4`, `sb → 2`).
type CaptureEnv = Vec<(Symbol, u64)>;
/// A repeated value parameter captured with two different values `(param, first,
/// second)` — the homogeneous-`Equals` conflict (E0749).
type CaptureConflict = Option<(Symbol, u64, u64)>;

/// Capture the impl head's symbolic value parameters from the concrete operands:
/// for every method parameter slot naming trait var `i`, unify its operand
/// against the impl head arg at position `i` (`String<4>` vs `String<sa>` → `sa
/// = 4`). Returns the binding env plus the first repeated-with-different-value
/// conflict `(param, first, second)`, if any (the homogeneous-`Equals` case).
fn capture_env(
    sig: &TraitMethodSig,
    operands: &[Ty],
    impl_args: &[Ty],
) -> (CaptureEnv, CaptureConflict) {
    let mut env: CaptureEnv = Vec::new();
    let mut conflict: CaptureConflict = None;
    for (i, &var) in sig.type_param_vars.iter().enumerate() {
        let Some(head_arg) = impl_args.get(i) else {
            continue;
        };
        for (slot, param) in sig.params.iter().enumerate() {
            if matches!(param, Ty::Var(v) if *v == var)
                && let Some(operand) = operands.get(slot)
            {
                unify_value_slots(operand, head_arg, &mut env, &mut conflict);
            }
        }
    }
    (env, conflict)
}

/// Unify one operand against an impl head arg at the value-slot level: where the
/// head carries a bare symbolic parameter (`Sym(Param sa)`) and the operand a
/// concrete literal (`Int(4)`), bind `sa = 4`; a second, different binding of
/// the same parameter records the conflict. Only the `Param` shape is captured —
/// a computed head slot (`sa + sb`) never appears in an input position.
fn unify_value_slots(
    operand: &Ty,
    head: &Ty,
    env: &mut Vec<(Symbol, u64)>,
    conflict: &mut Option<(Symbol, u64, u64)>,
) {
    let (Ty::Nominal { args: oargs, .. }, Ty::Nominal { args: hargs, .. }) = (operand, head) else {
        return;
    };
    for (o, h) in oargs.iter().zip(hargs) {
        if let (
            Ty::Value {
                value: ConstValue::Int(v),
                ..
            },
            Ty::Value {
                value: ConstValue::Sym(ConstExpr::Param(p)),
                ..
            },
        ) = (o, h)
        {
            match env.iter().find(|(s, _)| s == p) {
                Some((_, prev)) if prev != v && conflict.is_none() => {
                    *conflict = Some((*p, *prev, *v));
                }
                Some(_) => {}
                None => env.push((*p, *v)),
            }
        }
    }
}

/// Resolve `receiver.name(args…)` from the already-synthesized receiver type and
/// the already-synthesized explicit-argument types `arg_tys` (in call order).
/// `arity` is `args.len() + 1` — the receiver occupies the final parameter slot.
/// The operand list threaded to the coherence lookup is data-last:
/// `[arg_tys…, recv_ty]`, so a binary-op call carries its operand pair
/// (`plan_traits §1a`) and a one-input dot-call its single subject.
#[allow(clippy::too_many_arguments)] // the resolver threads the three project-global tables plus the const-eval context (interner + body provider) and the method span the size-fold diagnostics anchor at.
pub(crate) fn resolve_method_call(
    recv_ty: &Ty,
    name: Symbol,
    arity: usize,
    arg_tys: &[Ty],
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    caller_predicates: &[Predicate],
    ev: &ConstEvalCtx<'_>,
    method_span: Span,
) -> (MethodResolution, Option<Diagnostic>) {
    let candidate_traits = match recv_ty {
        Ty::Unknown => return (MethodResolution::Skip, None),
        Ty::Nothing => return (MethodResolution::NothingReceiver, None),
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
                PredicateBound::Concrete(_)
                | PredicateBound::Stub(_)
                | PredicateBound::Union(_) => None,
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
            let sig = trait_methods.lookup(trait_id, name, arity)?;
            Some(build_candidate(
                recv_ty,
                trait_id,
                sig,
                &operands,
                coherence,
                ev,
                method_span,
            ))
        })
        // Debt #62: drop candidates that are a genuine no-impl-for-the-operand-
        // tuple miss (a concrete receiver with a fully-determined key but no impl
        // row). Dropping is precisely the fix: if this was the only candidate the
        // match set empties and `select_candidate` yields `NotFound` → the same
        // E0728 the string case (`"a" + "b"`) already produces, instead of the
        // silent soft-`Unknown` resolution. `traits_for` matched on "receiver
        // participates in *some* row" — not the full operand pair — so a
        // participating-but-wrong-pair candidate reaches here; this is where the
        // full-key check finally gates it.
        .filter(|c| !c.concrete_miss)
        .collect();

    select_candidate(matches, recv_ty)
}

/// Build one name+arity-matched [`Candidate`]: bind every trait type parameter
/// (input vars to their operands, output-only vars to the impl's result arg with
/// its size arithmetic const-evaluated), then substitute the method's parameter
/// / receiver / return types. A method declared `(t: T) -> U` under `impl
/// Convert<Celsius, Fahrenheit>` thus takes `Celsius` and returns `Fahrenheit`,
/// both concrete rather than the fail-soft `Unknown`; `impl Concat<String<sa>,
/// String<sb>, String<sa + sb>>` returns the computed exact `String<6>`.
#[allow(clippy::too_many_arguments)] // the candidate builder threads the receiver, the candidate trait + its method sig, the data-last operands, the coherence table, the const-eval context, and the method span the size-fold diagnostics anchor at.
fn build_candidate(
    recv_ty: &Ty,
    trait_id: TraitId,
    sig: &TraitMethodSig,
    operands: &[Ty],
    coherence: &ProjectCoherenceTable,
    ev: &ConstEvalCtx<'_>,
    method_span: Span,
) -> Candidate {
    let (subst_map, capture_diag) =
        capture_and_subst(recv_ty, trait_id, sig, operands, coherence, ev, method_span);
    // The head args ARE this substitution, read in declaration order. Taken
    // before `subst_map` is consumed as a rewrite: the same binding that types
    // the call is the one recorded, so the two can never disagree.
    let head_args: Vec<Ty> = sig
        .type_param_vars
        .iter()
        .map(|var| {
            subst_map
                .iter()
                .find(|(v, _)| v == var)
                .map_or(Ty::Unknown, |(_, t)| t.clone())
        })
        .collect();
    let subst = |t: &Ty| crate::instantiate::subst_vars(t, &subst_map);
    // T-1b: the concrete impl the operand types select (the SAME input-position
    // key `capture_and_subst` binds through); a symbolic `Var` receiver has no
    // impl (its `impl_of` misses).
    let key_ids = input_key_ids(sig, operands);
    let impl_id = match recv_ty {
        Ty::Nominal { .. } => coherence.impl_for_inputs(trait_id, &key_ids),
        _ => None,
    };
    // Debt #62: a concrete nominal receiver whose full operand tuple is fully
    // determined (every input position a nominal head) yet finds NO impl row is a
    // genuine no-impl-for-the-operand-tuple miss — it must NOT resolve soft to
    // `Unknown` with zero diagnostics (`u32 + i32` under `Add<u32,u32,u32>` +
    // `Add<i32,i32,i32>` with no cross-sign impl). `resolve_method_call` drops
    // such a candidate so the call surfaces the ordinary unresolved E0728 family.
    // Three exclusions keep the fail-soft discipline intact:
    //   - a symbolic `Var` receiver has no impl **by design** (the `where`-bound
    //     path) — the `Ty::Nominal` guard skips it;
    //   - an under-determined key (an operand still `Unknown`/`Var` from an
    //     upstream error) — `input_key_is_complete` is false, so the call keeps
    //     fail-softing and never doubles the upstream diagnostic;
    //   - an **empty** projected key — a trait whose type parameter never reaches
    //     a method operand position (`Countable<T>` with `fn count(label, n)`,
    //     keyed by the fallback subject, not an operand tuple). There the empty
    //     key does not correspond to the registration key, so a missing row is not
    //     an operand-tuple miss: the receiver-fit check (E0702) owns that case.
    let concrete_miss = matches!(recv_ty, Ty::Nominal { .. })
        && impl_id.is_none()
        && !key_ids.is_empty()
        && input_key_is_complete(sig, operands);
    // Data-last: the receiver binds the *final* parameter; the leading
    // parameters are the call's explicit arguments.
    Candidate {
        trait_id,
        impl_id,
        concrete_miss,
        expected_recv: sig.params.last().map_or(Ty::Unknown, &subst),
        recv_param_span: sig.recv_param_span,
        params: sig.params.iter().map(&subst).collect(),
        name_span: sig.name_span,
        ret: subst(&sig.ret),
        head_args,
        capture_diag,
    }
}

/// Pick the resolution from the name+arity matches by the **receiver-as-final-argument**
/// rule (data-last): a candidate whose *final* parameter does not accept the
/// receiver's type is not callable as `r.f(…)` (the `someCat.count("x")` against
/// `fn count(label: String, n: Int)` case). Partitioning on that check first
/// means a wrong receiver neither resolves nor causes a spurious ambiguity:
/// exactly one accepting → resolved; many → **E0729**; none, but a match was
/// rejected only on the receiver → **E0702**; no match at all → **E0728**.
fn select_candidate(
    matches: Vec<Candidate>,
    recv_ty: &Ty,
) -> (MethodResolution, Option<Diagnostic>) {
    let total = matches.len();
    let (mut accepting, rejected): (Vec<Candidate>, Vec<Candidate>) = matches
        .into_iter()
        .partition(|c| assignable(recv_ty, &c.expected_recv));

    match accepting.len() {
        1 => {
            let c = accepting.pop().expect("len checked == 1");
            (
                MethodResolution::Resolved {
                    trait_id: c.trait_id,
                    impl_id: c.impl_id,
                    params: c.params,
                    arg_secondary: c.name_span,
                    ret: c.ret,
                    head_args: c.head_args,
                },
                c.capture_diag,
            )
        }
        // Deterministic pick by `TraitId` so the E0702 message is stable.
        0 => match rejected.into_iter().min_by_key(|c| c.trait_id) {
            // A UNIQUE name+arity match that a size-fold conflict rejected (the
            // homogeneous `Equals<String<n>>` called across buckets) surfaces the
            // guiding **E0749** — coerce one operand with the letter form — and
            // types soft `Unknown`, never the misleading receiver-mismatch E0702.
            Some(c) if total == 1 && c.capture_diag.is_some() => {
                (MethodResolution::Skip, c.capture_diag)
            }
            Some(c) => (
                MethodResolution::ReceiverMismatch {
                    expected: c.expected_recv,
                    param_span: c.recv_param_span,
                },
                None,
            ),
            None => (MethodResolution::NotFound, None),
        },
        _ => (
            MethodResolution::Ambiguous(accepting.into_iter().map(|c| c.trait_id).collect()),
            None,
        ),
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
    /// Debt #62: this candidate's receiver is a concrete nominal, its full
    /// operand tuple is determined, yet no impl row exists for that tuple — a
    /// genuine no-impl miss the resolver drops (so the call E0728s) rather than
    /// letting it resolve soft to `Unknown`. `false` for every resolvable
    /// candidate and for the fail-soft (symbolic / under-determined) cases.
    concrete_miss: bool,
    expected_recv: Ty,
    recv_param_span: Span,
    params: Vec<Ty>,
    name_span: Span,
    ret: Ty,
    /// The trait's type parameters bound to what this call site made them, in
    /// `TraitMethodSig::type_param_vars` order — `capture_and_subst`'s own
    /// substitution, read off in declaration order instead of being dropped
    /// once the parameter / return types are substituted. This is the impl
    /// instantiation (`crate::check::ImplInst`) the walker records.
    head_args: Vec<Ty>,
    /// A size-fold capture diagnostic (**E0748** overflow / **E0749** repeated
    /// value-param conflict), emitted only if this candidate is the resolution's
    /// basis. `None` for the common concrete / non-symbolic case.
    capture_diag: Option<Diagnostic>,
}

#[cfg(test)]
#[path = "method_call_tests.rs"]
mod tests;
