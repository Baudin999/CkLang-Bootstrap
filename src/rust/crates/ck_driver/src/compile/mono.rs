//! LC6 — **monomorphization**: deterministic template stamping of generic
//! `fn`s (plan.md §5; `docs/lowering.md` §4 LC6).
//!
//! A generic declaration is a **closed template** — never a polymorphic
//! runtime value, never dictionary/vtable passing. The driver enumerates each
//! `(fn × concrete type-args)` tuple reachable from the entry (the manifest
//! instantiations the typecheck recorded per call site,
//! [`ck_types::TypeckResults::generic_insts`] — pinned by the turbofish or by
//! the arguments, R11) and mints ONE stamped [`FnId`] per tuple through the
//! interner. The lowering pass then retargets each call's callee to its
//! stamp via the span-keyed [`GenericStamps`] channel (mirroring
//! [`super::maps::build_variant_facts`]'s driver-settles / pass-reads
//! discipline: `ck_lower` never sees the interner).
//!
//! Determinism (plan.md §5 "same source → same binary"): call sites are
//! walked in HIR arena order — never a hash-map iteration — so stamp minting
//! order, minted `FnId`s, and the discovery worklist are all reproducible.
//!
//! Recursion: a same-instantiation self-call substitutes to the same
//! `(fn, args)` key and reuses the stamp — no infinite stamping. A
//! **cross-instantiation** self-call (`f::<Maybe<T>>` inside `f<T>`) would
//! diverge; it is out of LC6's frame and reported as a real error, with a
//! defensive per-template stamp cap as the backstop for indirect cycles.

use ck_codegen::IntrinsicTargets;
use std::collections::HashMap;

use ck_hir::{ExprKind, FnData, FnId, FnKind, Interner, ItemRef, Resolution};
use ck_lower::{GenericStamps, MethodImpls};
use ck_types::{
    ConstValue, ParamBound, StampEval, StampSubst, Ty, TypeckResults, bound_free_slots,
};

use super::{CompileError, Tables};

/// An LC6 **monomorphization** refusal — the stage between F1 lowering and F2
/// codegen where the driver stamps each `(fn × concrete type-args)` tuple.
///
/// An enum rather than a rendered string, for the same reason
/// [`ck_lower::LowerError`] is one: the capability matrix
/// (`tests/capability/`) pins a cell to the error **variant**, never to a slice
/// of its prose, so rewording a message must not move a cell. [`Self::kind`] is
/// the name a `monomorphize:` line writes; [`std::fmt::Display`] is the text the
/// driver prints, and the two are separate on purpose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonoError {
    /// A generic template was reached on a lowering path that has no manifest
    /// instantiation for it. LC6 stamps the `fn main` run path and the
    /// `test fn` path; a generic call in an actor / mock entry body does not
    /// lower yet. Carries the template's name.
    NoInstantiation(String),
    /// A generic call whose instantiation kept an unsubstituted type variable
    /// after substitution — a driver bug surfaced honestly, never a guessed
    /// stamp. Carries the call site's span.
    UnsubstitutedVar(ck_span::Span),
    /// A generic `fn` calling ITSELF at different type arguments — the stamp
    /// set would not close, so it is outside LC6's frame. Carries the call
    /// site's span.
    SelfRecursion(ck_span::Span),
    /// A template past `MAX_STAMPS_PER_TEMPLATE` distinct instantiations —
    /// the defensive backstop for an indirect cross-instantiation cycle.
    /// Carries the template's name and the minting call site's span.
    StampCap(String, ck_span::Span),
    /// A call to a bound TEMPLATE (`docs/05-control.md` ruling 3) whose
    /// argument carries no bound to stamp it with: a bound-free value that is
    /// not the calling template's own parameter. Carries the argument's span.
    BoundFreeArgument(ck_span::Span),
    /// A bound template reached as itself, on a path that has no call to
    /// stamp it from: an effect operation's provider, which dispatch binds per
    /// operation rather than per call. Carries the template's name.
    UnstampedTemplate(String),
    /// A call to a template whose signature bounds a type by a `Size`
    /// parameter, reached with no number for it: the checker refused the
    /// argument (`E0767`), so this is a driver path that ran past a refusal.
    /// Carries the call's span.
    UnsettledBound(ck_span::Span),
}

impl MonoError {
    /// The variant's name — what a `# capability` `monomorphize:` line
    /// declares. Kept beside the variants so adding one without naming it does
    /// not compile.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::NoInstantiation(_) => "NoInstantiation",
            Self::UnsubstitutedVar(_) => "UnsubstitutedVar",
            Self::SelfRecursion(_) => "SelfRecursion",
            Self::StampCap(..) => "StampCap",
            Self::BoundFreeArgument(_) => "BoundFreeArgument",
            Self::UnstampedTemplate(_) => "UnstampedTemplate",
            Self::UnsettledBound(_) => "UnsettledBound",
        }
    }
}

impl std::fmt::Display for MonoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoInstantiation(name) => write!(
                f,
                "ckc: the generic fn `{name}` was called without a monomorphized \
                 instantiation on this path (LC6 stamps the `fn main` run path and \
                 the `test fn` path; generic calls in actor / mock entry bodies do \
                 not lower yet)"
            ),
            Self::UnsubstitutedVar(span) => write!(
                f,
                "ckc: monomorphization failed: the generic call at {span:?} kept an \
                 unsubstituted type variable — a type argument is pinned by the \
                 turbofish or by an argument, and this one was pinned by neither"
            ),
            Self::SelfRecursion(span) => write!(
                f,
                "ckc: monomorphization failed: cross-instantiation self-recursion at \
                 {span:?} (a generic fn calling itself at different type arguments \
                 is outside LC6's frame)"
            ),
            Self::StampCap(name, span) => write!(
                f,
                "ckc: monomorphization failed: `{name}` exceeded {MAX_STAMPS_PER_TEMPLATE} \
                 distinct instantiations (at {span:?}) — likely an indirect \
                 cross-instantiation recursion, which is outside LC6's frame"
            ),
            Self::UnstampedTemplate(name) => write!(
                f,
                "ckc: `{name}` is a bound template, stamped once per call from the bounds its \
                 arguments carry, and this path reached it with no call to stamp it from (an \
                 effect operation's provider is bound per operation, not per call)"
            ),
            Self::UnsettledBound(span) => write!(
                f,
                "ckc: monomorphization failed: the call at {span:?} supplies no number for a \
                 `Size` parameter its callee bounds a type by (a bound is a number the \
                 compiler has, never a run-time value)"
            ),
            Self::BoundFreeArgument(span) => write!(
                f,
                "ckc: monomorphization failed: the argument at {span:?} leaves its bound \
                 off, and the fn it is passed to reads that bound (a bound-free type is a \
                 parameter's alone; its caller supplies the number)"
            ),
        }
    }
}

/// Settle one body's T-1b impl-method dispatch table: for every `MethodCall`
/// with a dispatch (`TypeckResults::generic_insts`, the impl method the
/// operands selected), map its method-name span to the [`FnId`] the call runs —
/// the method itself, or the stamp of it `stamps` holds for this call when the
/// method is a template over its impl's binders ([`stamps_for_body`]). The
/// lowering pass reads this (never the interner) to rewrite each resolved method
/// call to a direct data-last `Call`. A call with no dispatch (a receiver still
/// symbolic, or a missing row) contributes nothing and keeps its pre-T-1b
/// lowering, which refuses it.
///
/// Direct-to-instruction (`plan_traits.md` §4): for each resolved call whose
/// impl body is a single floor leaf forwarding its parameters — the shape
/// [`ck_types::ConstEvalBodies::inline_leaf`] settles off the project-global
/// bodies — the leaf's [`FnId`] is recorded alongside, so the pass emits that
/// leaf inline (one machine op) rather than a `Call` to the one-instruction impl
/// fn. Purely a shape decision; a via-trait impl contributes no inline entry. The
/// call's arity is its argument count plus the receiver (data-last), the
/// parameter count the forward must cover.
///
/// One soundness cut on top of the shape: a leaf that needs a **turbofish** is
/// excluded. A leaf whose type is fixed by an explicit `::<T>` at the call site —
/// `Floor::fcvt_from_sint::<To, From>` (`To` is output-only), `Floor::load::<T>`
/// — has codegen read that pin off a **per-call-site turbofish** keyed by the
/// callee span (`mem_types`); relocating the call to the operator site would
/// orphan the pin. A leaf whose every type parameter is bound by a **parameter
/// type** (`iadd<T>(a: T, b: T)`, `slt<T>`, `fadd<F>`) infers its instantiation
/// from its operands — no turbofish, safe to relocate. The cut is structural
/// (which type params appear in which parameter positions of the leaf's lifted
/// signature), never the leaf's opcode name.
pub(crate) fn method_impls_for_body(
    hir: &ck_hir::Body,
    types: &TypeckResults,
    stamps: &GenericStamps,
    tables: &Tables,
) -> MethodImpls {
    let mut table = MethodImpls::new();
    for (&expr_id, dispatch) in &types.generic_insts {
        let ExprKind::MethodCall {
            method_span, args, ..
        } = &hir.expr(expr_id).kind
        else {
            continue;
        };
        if let Some(stamped) = stamps.lookup(*method_span) {
            table.insert(*method_span, stamped);
            continue;
        }
        table.insert(*method_span, dispatch.fn_id);
        let arity = args.len() + 1; // data-last: the method arguments + the receiver.
        if let Some(leaf) = tables.const_eval.inline_leaf(dispatch.fn_id, arity)
            && leaf_needs_no_turbofish(leaf, tables)
        {
            table.insert_inline(*method_span, leaf);
        }
    }
    table
}

/// Whether `leaf` needs **no** call-site turbofish — every type parameter of its
/// lifted signature appears in at least one parameter type, so its instantiation
/// is inferred from its operands and the call may be relocated (inlined) to
/// another span. A leaf with an output-only type parameter (`fcvt_from_sint`'s
/// `To`, `load`'s `T` — bound by the `::<…>` codegen keys by span) is excluded, as
/// is a leaf with no lifted signature (unsafe to relocate — never guessed).
fn leaf_needs_no_turbofish(leaf: FnId, tables: &Tables) -> bool {
    let Some(sig) = tables.signatures.fn_signature(leaf) else {
        return false;
    };
    let mut param_vars = std::collections::HashSet::new();
    for p in &sig.params {
        collect_ty_vars(p, &mut param_vars);
    }
    sig.type_param_vars()
        .into_iter()
        .all(|v| param_vars.contains(&v))
}

/// Collect every [`TypeVarId`] mentioned anywhere in `ty` into `out` — the
/// operand-inference probe of [`leaf_needs_no_turbofish`] (a type param bound by
/// a parameter is inferable; one absent from every parameter needs a turbofish).
fn collect_ty_vars(ty: &Ty, out: &mut std::collections::HashSet<ck_types::TypeVarId>) {
    match ty {
        Ty::Var(v) => {
            out.insert(*v);
        }
        Ty::Nominal { args, .. } => {
            for a in args {
                collect_ty_vars(a, out);
            }
        }
        Ty::Union(members) => {
            for m in members {
                collect_ty_vars(m, out);
            }
        }
        Ty::Tuple(components) => {
            for c in components {
                collect_ty_vars(c, out);
            }
        }
        Ty::NamedTuple(components) => {
            for (_, c) in components {
                collect_ty_vars(c, out);
            }
        }
        Ty::Fn { params, ret } => {
            for p in params {
                collect_ty_vars(p, out);
            }
            collect_ty_vars(ret, out);
        }
        Ty::Value { ty, .. } => collect_ty_vars(ty, out),
        Ty::Nothing | Ty::Unit | Ty::Existential(_) | Ty::Unknown => {}
    }
}

/// The defensive backstop against indirect cross-instantiation recursion
/// (`f → g → f` at ever-new type arguments): one generic template may stamp
/// at most this many distinct instantiations per compile. Real programs sit
/// far below it; hitting it is reported, never silently truncated.
const MAX_STAMPS_PER_TEMPLATE: usize = 32;

/// One minted stamp: a generic template's [`FnId`], the concrete type
/// arguments it was instantiated at, and the fresh [`FnId`] the copy owns.
struct StampEntry {
    orig: FnId,
    args: Vec<Ty>,
    stamped: FnId,
}

/// The per-compile stamp registry: `(template, type-args) → stamped FnId`,
/// shared across every body one compile discovers so the same instantiation
/// is emitted exactly once. Lookup is a linear scan — `Ty` carries no `Hash`
/// / `Ord`, instantiation counts are tiny, and a `Vec` keeps iteration
/// deterministic by construction.
pub(crate) struct MonoTable {
    stamps: Vec<StampEntry>,
    /// The closure's bound templates (`super::bound_templates`): a call to
    /// one is stamped per argument type even with no turbofish.
    templates: super::bound_templates::BoundTemplates,
    /// Each effect operation whose provider is one of `templates`, mapped to
    /// that provider (`crate::dispatch::template_providers`). A call to such an
    /// operation is stamped per call, as a direct call to the template is.
    op_providers: HashMap<ck_hir::OpId, FnId>,
    /// The closure's impl methods with binders (`super::impl_templates`):
    /// which of its binders each one's stamp is keyed by.
    impl_templates: super::impl_templates::ImplTemplates,
}

impl MonoTable {
    /// An empty registry over the closure's templates, read off `tables`.
    pub(crate) fn new(tables: &Tables) -> Self {
        Self {
            stamps: Vec::new(),
            templates: tables.bound_templates.clone(),
            op_providers: HashMap::new(),
            impl_templates: tables.impl_templates.clone(),
        }
    }

    /// Stamp every call to an operation in `op_providers` at its provider.
    /// Set on the emit paths, which know the environment the decision reads.
    pub(crate) fn dispatch_templates(&mut self, op_providers: HashMap<ck_hir::OpId, FnId>) {
        self.op_providers = op_providers;
    }

    /// Whether `fn_id` is a bound template, which never lowers as itself.
    pub(crate) fn is_bound_template(&self, fn_id: FnId) -> bool {
        self.templates.contains_key(&fn_id)
    }

    /// Whether `fn_id`, declared with `sig`, never lowers as itself: a bound
    /// template, an impl method whose template mentions one of its impl's
    /// binders, or a generic `fn`.
    pub(crate) fn is_template(&self, fn_id: FnId, sig: &ck_types::FnSignature) -> bool {
        self.is_bound_template(fn_id)
            || self
                .impl_templates
                .get(&fn_id)
                .map_or(!sig.type_params.is_empty(), |used| used.contains(&true))
    }

    /// Refuse `fn_id` reached as itself when it is a template: a bound
    /// template has no call here to stamp it from, a generic one no pins.
    ///
    /// # Errors
    /// [`MonoError::UnstampedTemplate`] for a bound template,
    /// [`MonoError::NoInstantiation`] for any other template.
    pub(crate) fn refuse_unstamped(
        &self,
        fn_id: FnId,
        sig: &ck_types::FnSignature,
        interner: &Interner,
    ) -> Result<(), CompileError> {
        if !self.is_template(fn_id, sig) {
            return Ok(());
        }
        let name = interner.resolve(interner.fn_data(fn_id).name).to_owned();
        Err(CompileError::Monomorphize(
            if self.is_bound_template(fn_id) {
                MonoError::UnstampedTemplate(name)
            } else {
                MonoError::NoInstantiation(name)
            },
        ))
    }

    /// The binder half of a dispatch's stamp key: its arguments, each binder
    /// the target's template never mentions blanked to [`Ty::Unknown`] so a
    /// value it does not read cannot split its copies. `None` when the target
    /// is no template over its binders, and the call runs it as itself.
    fn binder_key(&self, dispatch: &ck_types::GenericInst) -> Option<Vec<Ty>> {
        match self.impl_templates.get(&dispatch.fn_id) {
            Some(used) => used.contains(&true).then(|| {
                dispatch
                    .args
                    .iter()
                    .zip(used)
                    .map(|(arg, &u)| if u { arg.clone() } else { Ty::Unknown })
                    .collect()
            }),
            None => (!dispatch.args.is_empty()).then(|| dispatch.args.clone()),
        }
    }

    /// What one stamp fixes, read back off its key: each bound-free parameter
    /// paired with the argument type the stamp was minted for, and each
    /// `Size` parameter the signature names paired with its value. The key is
    /// `args` after the `n_type_params` turbofish pins, in that order. Empty
    /// unless `orig` is a template.
    pub(crate) fn bound_stamp(&self, orig: FnId, args: &[Ty], n_type_params: usize) -> BoundStamp {
        let Some(key) = self.templates.get(&orig) else {
            return BoundStamp::default();
        };
        let mut rest = args.iter().skip(n_type_params);
        let bounds = key
            .bound_free
            .iter()
            .copied()
            .zip(rest.by_ref().take(key.bound_free.len()).cloned())
            .collect();
        let sizes = key
            .sizes
            .iter()
            .copied()
            .zip(rest)
            .filter_map(|(b, t)| match t {
                Ty::Value {
                    value: ConstValue::Int(v),
                    ..
                } => Some((b, *v)),
                _ => None,
            })
            .collect();
        BoundStamp { bounds, sizes }
    }

    /// The bound half of a call's stamp key: the argument type at each of the
    /// template's bound-free parameters. `Ok(None)` when `target` is no
    /// template.
    ///
    /// # Errors
    /// [`MonoError::BoundFreeArgument`] for an argument that is itself
    /// bound-free, which no stamp can be keyed by.
    fn bound_args(
        &self,
        target: FnId,
        callee: ck_hir::ExprId,
        args: &[ck_hir::ExprId],
        cx: (&ck_hir::Body, &TypeckResults, &Interner),
    ) -> Result<Option<Vec<Ty>>, CompileError> {
        let (hir, types, interner) = cx;
        let Some(key) = self.templates.get(&target) else {
            return Ok(None);
        };
        let mut out = Vec::with_capacity(key.bound_free.len() + key.sizes.len());
        for &i in &key.bound_free {
            let Some(&arg) = args.get(i) else {
                return Ok(None);
            };
            match types.types.get(&arg) {
                Some(ty @ Ty::Nominal { .. }) if bound_free_slots(ty, interner).is_empty() => {
                    out.push(ty.clone());
                }
                _ => {
                    return Err(CompileError::Monomorphize(MonoError::BoundFreeArgument(
                        hir.expr(arg).span,
                    )));
                }
            }
        }
        // Each `Size` bound the call supplied, settled to a number by the
        // caller's own stamp when the caller passed its parameter on.
        let supplied = types
            .param_bound_args
            .get(&callee)
            .map_or(&[][..], Vec::as_slice);
        for bound in &key.sizes {
            // By position: an operation's signature and its provider's name
            // the same parameter, and only the position is the contract.
            match supplied
                .iter()
                .find(|(b, _)| b.index == bound.index && b.field == bound.field)
            {
                Some((_, value @ ConstValue::Int(_))) => out.push(Ty::Value {
                    name: bound.name,
                    ty: Box::new(Ty::Unit),
                    value: value.clone(),
                }),
                _ => {
                    return Err(CompileError::Monomorphize(MonoError::UnsettledBound(
                        hir.expr(callee).span,
                    )));
                }
            }
        }
        Ok(Some(out))
    }

    /// One stamp's signature: its binders substituted, then its bounds
    /// settled, with the substitution and the bound stamp the body rewrite
    /// reuses. `None` for a `fn` with no lifted signature.
    pub(crate) fn stamp_signature(
        &self,
        tables: &Tables,
        (orig, args): (FnId, &[Ty]),
        interner: &Interner,
    ) -> Option<(StampSubst, Vec<Ty>, Ty, BoundStamp)> {
        let sig = tables.signatures.fn_signature(orig)?;
        let n = sig.type_params.len();
        let subst = StampSubst::new(&sig.type_params, args.get(..n).unwrap_or(args));
        let ev = stamp_eval(tables, interner);
        let mut params: Vec<Ty> = sig.params.iter().map(|p| subst.apply(p, &ev)).collect();
        let mut ret = subst.apply(&sig.ret, &ev);
        let bound = self.bound_stamp(orig, args, n);
        bound.settle_signature(&mut params, &mut ret);
        Some((subst, params, ret, bound))
    }

    /// The checked results one stamp of `orig` at `args` lowers with: the
    /// template's `types` in the stamp ([`TypeckResults::stamped`]) and its
    /// bounds settled ([`apply_bound_stamp`] over the stamp's settled
    /// signature). The ONE rewrite the emit paths and the size query run.
    pub(crate) fn stamped_results(
        &self,
        tables: &Tables,
        stamp: (FnId, &[Ty]),
        (types, hir): (TypeckResults, &ck_hir::Body),
        interner: &Interner,
    ) -> TypeckResults {
        let Some((subst, params, _, bound)) = self.stamp_signature(tables, stamp, interner) else {
            return types;
        };
        let stamped = types.stamped(hir, &subst, &stamp_eval(tables, interner));
        apply_bound_stamp(stamped, hir, &bound, &params)
    }

    /// The stamp already minted for `(orig, args)`, if any.
    fn lookup(&self, orig: FnId, args: &[Ty]) -> Option<FnId> {
        self.stamps
            .iter()
            .find(|e| e.orig == orig && e.args == args)
            .map(|e| e.stamped)
    }

    /// How many instantiations `orig` has stamped so far (the cap input).
    fn count_for(&self, orig: FnId) -> usize {
        self.stamps.iter().filter(|e| e.orig == orig).count()
    }

    /// Reverse lookup: the `(template, type-args)` a minted `stamped` [`FnId`]
    /// came from, if it names a stamp (`None` for a plain, un-stamped fn). The
    /// cross-module lowering path (`compile::cross_module`) reads it to lower a
    /// stamped copy referenced from another module — the template body, its
    /// type arguments substituted throughout, emitted under `stamped` — the
    /// SAME registry the entry's `stamps_for_body` minted into, so a stamp
    /// minted while lowering `fn main` is recognized when its module lowers it.
    pub(crate) fn stamp_origin(&self, stamped: FnId) -> Option<(FnId, &[Ty])> {
        self.stamps
            .iter()
            .find(|e| e.stamped == stamped)
            .map(|e| (e.orig, e.args.as_slice()))
    }
}

/// One stamp the discovery worklist still has to lower: the template to read
/// the declaration/body from, the minted identity to emit under, and the
/// concrete type arguments to substitute throughout.
pub(crate) struct PendingStamp {
    /// The generic template declaration.
    pub(crate) orig: FnId,
    /// The minted specialized identity the copy is emitted as.
    pub(crate) stamped: FnId,
    /// The concrete type arguments, in the template's declaration order.
    pub(crate) args: Vec<Ty>,
}

/// The stamping context of the body being walked: `None` for a non-generic
/// body; `Some((template, args))` while enumerating a stamped copy's own
/// call sites — the cross-instantiation self-recursion guard reads it.
pub(crate) type StampCx<'a> = Option<(FnId, &'a [Ty])>;

/// Enumerate one HIR body's dispatches (LC6): read each call's recorded
/// dispatch off `types` (already rewritten for the enclosing stamp — its args
/// are concrete), mint-or-reuse the stamp for each template it targets, queue
/// newly minted stamps onto `pending`, and return the span-keyed
/// [`GenericStamps`] table the lowering pass retargets through: a `Call`'s
/// callee span, and a `MethodCall`'s method span ([`method_impls_for_body`]
/// reads those). A dispatch to a fn that is no template retargets to the fn
/// itself (a pinned trait call's impl method). Intrinsic callees
/// (`Memory::load::<T>` — machine-op leaves, not user fns) contribute nothing.
///
/// # Errors
/// [`CompileError::Monomorphize`] for a key that is not concrete (a variable
/// or a binder that survived the enclosing stamp — a driver bug surfaced
/// honestly, never a guessed stamp), a cross-instantiation self-recursion, or
/// a template past the stamp cap.
pub(crate) fn stamps_for_body(
    hir: &ck_hir::Body,
    types: &TypeckResults,
    intrinsics: &IntrinsicTargets,
    interner: &mut Interner,
    table: &mut MonoTable,
    pending: &mut Vec<PendingStamp>,
    current: StampCx<'_>,
) -> Result<GenericStamps, CompileError> {
    let mut stamps = GenericStamps::new();
    // HIR arena order — deterministic; never a HashMap iteration.
    for (idx, expr) in hir.iter().enumerate() {
        let call = ck_hir::ExprId(u32::try_from(idx).unwrap_or(u32::MAX));
        let site = match &expr.kind {
            ExprKind::Call { callee, args } => CallSite {
                key: *callee,
                span: hir.expr(*callee).span,
                operands: args.clone(),
            },
            ExprKind::MethodCall {
                receiver,
                method_span,
                args,
                ..
            } => CallSite {
                key: call,
                span: *method_span,
                operands: args.iter().copied().chain([*receiver]).collect(),
            },
            _ => continue,
        };
        let Some((fn_id, key)) = stamp_key(&site, table, (hir, types, interner))? else {
            continue;
        };
        if intrinsics.contains(fn_id) {
            continue;
        }
        let Some(key) = key else {
            stamps.insert(site.span, fn_id);
            continue;
        };
        if key.iter().any(is_unsettled) {
            return Err(CompileError::Monomorphize(MonoError::UnsubstitutedVar(
                site.span,
            )));
        }
        if let Some((cur_fn, cur_args)) = current
            && fn_id == cur_fn
            && key != cur_args
        {
            return Err(CompileError::Monomorphize(MonoError::SelfRecursion(
                site.span,
            )));
        }
        let stamped = match table.lookup(fn_id, &key) {
            Some(existing) => existing,
            None => mint_stamp(fn_id, &key, site.span, interner, table, pending)?,
        };
        stamps.insert(site.span, stamped);
    }
    Ok(stamps)
}

/// One call as the stamper reads it: the node its dispatch is keyed by (a
/// `Call`'s callee, the `MethodCall` itself), the span lowering retargets by,
/// and its operands in parameter order (a method call's receiver last).
struct CallSite {
    key: ck_hir::ExprId,
    span: ck_span::Span,
    operands: Vec<ck_hir::ExprId>,
}

/// What one call runs: the `fn`, and its stamp key when the fn is a template.
type StampTarget = (FnId, Option<Vec<Ty>>);

/// One call's stamp target and key: the `fn` it runs, and — when that fn is a
/// template — the arguments that key its stamp: the dispatch's binder
/// arguments ([`MonoTable::binder_key`]), then, for a bound template, the
/// argument type at each bound-free parameter (ruling 3). `Some((fn, None))`
/// runs the fn as itself; `Ok(None)` is a call that dispatches nothing here.
fn stamp_key(
    site: &CallSite,
    table: &MonoTable,
    cx: (&ck_hir::Body, &TypeckResults, &Interner),
) -> Result<Option<StampTarget>, CompileError> {
    let (hir, types, _) = cx;
    let dispatch = types.generic_insts.get(&site.key);
    let target = match (dispatch, &hir.expr(site.key).kind) {
        (Some(d), _) => d.fn_id,
        (None, ExprKind::Ref(Resolution::Item(ItemRef::Fn(id)))) => *id,
        // An operation whose provider is a template: the call names the
        // effect, and its stamp is the provider's, keyed by this call.
        (None, ExprKind::Ref(Resolution::Op(op))) => match table.op_providers.get(op) {
            Some(provider) => *provider,
            None => return Ok(None),
        },
        (None, _) => return Ok(None),
    };
    let binders = dispatch.and_then(|d| table.binder_key(d));
    let bounds = table.bound_args(target, site.key, &site.operands, cx)?;
    Ok(match (binders, bounds) {
        (None, None) => dispatch.map(|_| (target, None)),
        (binders, bounds) => {
            let mut key = binders.unwrap_or_default();
            key.extend(bounds.unwrap_or_default());
            Some((target, Some(key)))
        }
    })
}

/// Mint a fresh stamped [`FnId`] for `(orig, args)`: allocate an interner fn
/// whose name is the template's name suffixed with the rendered type
/// arguments (informational — the emitted symbol is keyed by the `FnId`
/// itself), register it in the table, and queue it for discovery.
fn mint_stamp(
    orig: FnId,
    args: &[Ty],
    span: ck_span::Span,
    interner: &mut Interner,
    table: &mut MonoTable,
    pending: &mut Vec<PendingStamp>,
) -> Result<FnId, CompileError> {
    if table.count_for(orig) >= MAX_STAMPS_PER_TEMPLATE {
        let name = interner.resolve(interner.fn_data(orig).name).to_owned();
        return Err(CompileError::Monomorphize(MonoError::StampCap(name, span)));
    }
    let orig_data = interner.fn_data(orig);
    let (orig_name, orig_span) = (orig_data.name, orig_data.span);
    let rendered: Vec<String> = args
        .iter()
        .map(|a| ck_types::display(a, interner).to_string())
        .collect();
    let stamped_name = format!(
        "{base}${args}",
        base = interner.resolve(orig_name),
        args = rendered.join(", ")
    );
    let name = interner.intern(&stamped_name);
    let stamped = interner.alloc_fn(FnData {
        name,
        // The stamp inherits the template's declaration span (the projection
        // invariant): a diagnostic against the copy blames the real source.
        span: orig_span,
        kind: FnKind::Regular,
    });
    table.stamps.push(StampEntry {
        orig,
        args: args.to_vec(),
        stamped,
    });
    pending.push(PendingStamp {
        orig,
        stamped,
        args: args.to_vec(),
    });
    Ok(stamped)
}

/// What one bound stamp fixes ([`MonoTable::bound_stamp`]).
#[derive(Clone, Debug, Default)]
pub(crate) struct BoundStamp {
    /// Each bound-free parameter's position and the argument type it takes.
    pub(crate) bounds: Vec<(usize, Ty)>,
    /// Each `Size` parameter the signature bounds a type by, and its value.
    pub(crate) sizes: Vec<(ParamBound, u64)>,
}

impl BoundStamp {
    /// Retype one stamp's signature: each bound-free parameter to its
    /// argument type, then every bound read off a parameter to its number,
    /// parameter by parameter (a parameter names only earlier ones), then the
    /// return type.
    pub(crate) fn settle_signature(&self, params: &mut [Ty], ret: &mut Ty) {
        for (i, ty) in &self.bounds {
            if let Some(p) = params.get_mut(*i) {
                *p = ty.clone();
            }
        }
        for i in 0..params.len() {
            let settled =
                ck_types::map_param_bounds(&params[i], &|b| self.value_of(b, &params[..i]));
            params[i] = settled;
        }
        *ret = ck_types::map_param_bounds(ret, &|b| self.value_of(b, params));
    }

    /// The number `bound` is in this stamp, read off the stamp's parameter
    /// types `params` (the ONE reading, `ck_types::bound_value`).
    fn value_of(&self, bound: &ParamBound, params: &[Ty]) -> Option<ConstValue> {
        ck_types::bound_value(bound, params, &|i| {
            self.sizes
                .iter()
                .find(|(b, _)| b.index == i)
                .map(|(_, v)| ConstValue::Int(*v))
        })
    }
}

/// `docs/05-control.md` ruling 3 and "A bound may be an argument": the
/// checked results one stamped copy lowers with. Its bound-free parameters
/// are retyped to the argument types the stamp was minted for, then every
/// bound the body's types read off a parameter is settled to its number,
/// read off `params`, the stamp's settled parameter types
/// ([`BoundStamp::settle_signature`]). A copy with no bounds is returned
/// untouched.
pub(crate) fn apply_bound_stamp(
    types: TypeckResults,
    hir: &ck_hir::Body,
    stamp: &BoundStamp,
    params: &[Ty],
) -> TypeckResults {
    if stamp.bounds.is_empty() && stamp.sizes.is_empty() {
        return types;
    }
    let locals: Vec<(ck_hir::LocalId, Ty)> = stamp
        .bounds
        .iter()
        .filter_map(|(i, ty)| {
            types
                .param_locals
                .get(*i)
                .copied()
                .flatten()
                .map(|l| (l, ty.clone()))
        })
        .collect();
    types
        .bound_stamped(hir, &locals)
        .param_stamped(&|b| stamp.value_of(b, params))
}

/// The project tables one stamp's type work reads (`ck_types::StampEval`).
pub(crate) fn stamp_eval<'a>(tables: &'a Tables, interner: &'a Interner) -> StampEval<'a> {
    StampEval::new(
        &tables.coherence,
        &tables.trait_methods,
        &tables.signatures,
        &tables.const_eval,
        interner,
    )
}

/// Whether a stamp-key argument is not yet a fact: a type variable or a
/// symbolic binder value anywhere in it, the "not concrete" probe the stamping
/// honesty check uses. A blanked binder ([`Ty::Unknown`], one the template never
/// mentions) is settled: no copy reads it.
fn is_unsettled(ty: &Ty) -> bool {
    match ty {
        Ty::Var(_)
        | Ty::Value {
            value: ConstValue::Sym(_) | ConstValue::Param(_),
            ..
        } => true,
        Ty::Value { ty, .. } => is_unsettled(ty),
        Ty::Nominal { args, .. } => args.iter().any(is_unsettled),
        Ty::Union(members) => members.iter().any(is_unsettled),
        Ty::Tuple(components) => components.iter().any(is_unsettled),
        Ty::NamedTuple(components) => components.iter().any(|(_, c)| is_unsettled(c)),
        Ty::Fn { params, ret } => params.iter().any(is_unsettled) || is_unsettled(ret),
        Ty::Nothing | Ty::Unit | Ty::Existential(_) | Ty::Unknown => false,
    }
}
