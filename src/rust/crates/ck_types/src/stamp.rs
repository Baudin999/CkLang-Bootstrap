//! A stamped copy's **type work**: the rewrites a template's checked results
//! undergo before one monomorphized copy lowers. Split from [`crate::check`]
//! (R3) when the second joined the first.
//!
//! - [`TypeckResults::stamped`] (LC6): a template's binders, each replaced by
//!   what the stamp makes it — a generic `fn`'s `Var`s pinned by the turbofish,
//!   an impl method's impl binders bound by the call (`crate::impl_inst`) —
//!   and every method call whose receiver was symbolic resolved again against
//!   the stamp's concrete types, through the same resolver the checker ran
//!   (`method_call::resolve_method_call`).
//! - [`TypeckResults::bound_stamped`] (`docs/05-control.md` ruling 3): a
//!   bound-free parameter's type, supplied by the caller's argument.
//! - [`TypeckResults::param_stamped`] (`docs/05-control.md`, "A bound may be
//!   an argument"): each bound a signature reads off a parameter, supplied by
//!   the call.
//!
//! None re-infers anything. The body is checked once against its template and
//! each copy is a deterministic rewrite of those results; re-resolving a
//! symbolic receiver asks coherence the question the template could not, and
//! nothing else.

use ck_hir::{Body, ExprId, ExprKind, LocalId, Resolution, Symbol};

use crate::bound_free::value_arg;
use crate::check::{GenericInst, TypeckResults};
use crate::coherence::ProjectCoherenceTable;
use crate::const_eval::{ConstEvalBodies, ConstEvalCtx, subst_and_eval_ty};
use crate::lift::{GenericParam, GenericParamKind};
use crate::param_bound::map_param_bounds;
use crate::signature::SignatureTable;
use crate::trait_methods::TraitMethodTable;
use crate::{BoundRead, ConstExpr, ConstValue, ParamBound, Ty, TypeVarId};

/// What one stamp makes each binder of a template's signature: a type for a
/// type binder, a value for a value binder. Built from the binders and the
/// stamp's arguments in the same order ([`GenericInst::args`]).
#[derive(Debug, Default)]
pub struct StampSubst {
    vars: Vec<(TypeVarId, Ty)>,
    values: Vec<(Symbol, ConstValue)>,
}

impl StampSubst {
    /// Pair a signature's `binders` (`FnSignature::type_params`) with a
    /// stamp's `args`. An argument the stamp left [`Ty::Unknown`] (a binder
    /// the template never mentions) substitutes nothing.
    #[must_use]
    pub fn new(binders: &[GenericParam], args: &[Ty]) -> Self {
        let mut out = Self::default();
        for (binder, arg) in binders.iter().zip(args) {
            match (binder.kind, arg) {
                (_, Ty::Unknown) | (GenericParamKind::Param { .. }, _) => {}
                (GenericParamKind::Type { var }, _) => out.vars.push((var, arg.clone())),
                (GenericParamKind::Value { .. }, Ty::Value { value, .. }) => {
                    out.values.push((binder.name, value.clone()));
                }
                (GenericParamKind::Value { .. }, _) => {}
            }
        }
        out
    }

    /// The type-variable half, for the signature rewrites that need only it.
    #[must_use]
    pub fn vars(&self) -> &[(TypeVarId, Ty)] {
        &self.vars
    }

    /// `ty` in this stamp: each binder's variable replaced, then each symbolic
    /// value that names a value binder rewritten over the stamp's value and
    /// folded when nothing symbolic is left (`List<Int, n>` at `n = 8` is
    /// `List<Int, 8>`, `String<sa + sb>` at `4, 2` is `String<6>`).
    #[must_use]
    pub fn apply(&self, ty: &Ty, ev: &StampEval<'_>) -> Ty {
        let ty = crate::instantiate::subst_vars(ty, &self.vars);
        if self.values.is_empty() {
            return ty;
        }
        self.apply_values(&ty, ev)
    }

    /// A bound read in this stamp: a read of one of its value binders is the
    /// number the stamp gives it.
    fn settle_read(&self, read: BoundRead) -> BoundRead {
        match read {
            BoundRead::Binder(b) => match self.values.iter().find(|(n, _)| *n == b) {
                Some((_, ConstValue::Int(v))) => BoundRead::Folded(*v),
                _ => read,
            },
            other => other,
        }
    }

    /// One recorded value named `name` in this stamp: a symbolic one over a
    /// value binder is folded as [`Self::apply`] folds a type's value slot.
    fn apply_value(&self, name: Symbol, value: &ConstValue, ev: &StampEval<'_>) -> ConstValue {
        let ConstValue::Sym(expr) = value else {
            return value.clone();
        };
        match self.fold(name, &Ty::Unknown, expr, ev) {
            Ty::Value { value, .. } => value,
            _ => value.clone(),
        }
    }

    fn apply_values(&self, ty: &Ty, ev: &StampEval<'_>) -> Ty {
        let each = |ts: &[Ty]| {
            ts.iter()
                .map(|t| self.apply_values(t, ev))
                .collect::<Vec<_>>()
        };
        match ty {
            Ty::Value {
                name,
                ty: decl,
                value: ConstValue::Sym(expr),
            } => self.fold(*name, decl, expr, ev),
            Ty::Nominal { id, args } => Ty::nominal(*id, each(args)),
            Ty::Union(members) => Ty::union(each(members)),
            Ty::Tuple(components) => Ty::Tuple(each(components)),
            Ty::NamedTuple(components) => Ty::NamedTuple(
                components
                    .iter()
                    .map(|(n, c)| (*n, self.apply_values(c, ev)))
                    .collect(),
            ),
            Ty::Fn { params, ret } => Ty::func(each(params), self.apply_values(ret, ev)),
            other => other.clone(),
        }
    }

    /// One symbolic value slot in this stamp: its binders replaced, and folded
    /// to a number when none is left. A fold that cannot finish keeps the
    /// symbolic value, which lowering refuses rather than guess.
    fn fold(&self, name: Symbol, decl: &Ty, expr: &ConstExpr, ev: &StampEval<'_>) -> Ty {
        let expr = self.subst_expr(expr);
        let value = Ty::Value {
            name,
            ty: Box::new(decl.clone()),
            value: ConstValue::Sym(expr),
        };
        subst_and_eval_ty(&value, &[], &ev.cx).unwrap_or(value)
    }

    fn subst_expr(&self, expr: &ConstExpr) -> ConstExpr {
        match expr {
            ConstExpr::Param(p) => match self.values.iter().find(|(n, _)| n == p) {
                Some((_, ConstValue::Int(v))) => ConstExpr::Lit(*v),
                Some((_, ConstValue::Sym(e))) => e.clone(),
                _ => expr.clone(),
            },
            ConstExpr::Call { method, args } => ConstExpr::Call {
                method: *method,
                args: args.iter().map(|a| self.subst_expr(a)).collect(),
            },
            ConstExpr::Lit(_) => expr.clone(),
        }
    }
}

/// The project tables a stamp reads: the const-eval context its size folds run
/// through, and the coherence and signature tables a symbolic receiver is
/// resolved against again.
pub struct StampEval<'a> {
    cx: ConstEvalCtx<'a>,
    signatures: &'a SignatureTable,
}

impl<'a> StampEval<'a> {
    /// The context over the closure's finished tables.
    #[must_use]
    pub fn new(
        coherence: &'a ProjectCoherenceTable,
        trait_methods: &'a TraitMethodTable,
        signatures: &'a SignatureTable,
        bodies: &'a ConstEvalBodies,
        interner: &'a ck_hir::Interner,
    ) -> Self {
        Self {
            cx: ConstEvalCtx {
                coherence,
                trait_methods,
                interner,
                bodies,
            },
            signatures,
        }
    }
}

impl TypeckResults {
    /// LC6 — the view one **stamp** lowers with: every recorded type
    /// (expressions, locals, and the arguments of nested [`GenericInst`]s)
    /// rewritten by `subst` ([`StampSubst::apply`]), then each method call on
    /// a receiver that was symbolic in the template dispatched against the
    /// stamp's types (`settle_symbolic_dispatch`, below). This is the whole of
    /// template stamping's type work: a generic body is checked ONCE against
    /// its closed template, and each monomorphized copy lowers with this
    /// deterministic rewrite — no re-inference, no solving (plan.md §5).
    #[must_use]
    pub fn stamped(&self, hir: &Body, subst: &StampSubst, ev: &StampEval<'_>) -> TypeckResults {
        let sub = |t: &Ty| subst.apply(t, ev);
        let mut out = TypeckResults {
            types: self.types.iter().map(|(&k, v)| (k, sub(v))).collect(),
            locals: self.locals.iter().map(|(&k, v)| (k, sub(v))).collect(),
            mut_locals: self.mut_locals.clone(),
            leaf_reprs: self.leaf_reprs.clone(),
            resolved_method: self.resolved_method.clone(),
            generic_insts: self
                .generic_insts
                .iter()
                .map(|(&k, gi)| {
                    (
                        k,
                        GenericInst {
                            fn_id: gi.fn_id,
                            args: gi.args.iter().map(&sub).collect(),
                        },
                    )
                })
                .collect(),
            // A read of a value binder is the stamp's number for it; a `Var`
            // never names a bound, so every other read stays as it was.
            bound_reads: self
                .bound_reads
                .iter()
                .map(|(&k, read)| (k, subst.settle_read(*read)))
                .collect(),
            param_locals: self.param_locals.clone(),
            bound_free_params: self.bound_free_params.clone(),
            // A value this body passes on as a bound may be one of its own
            // binders (`c.size` on `c: String<n>`); in the stamp it is the
            // number the nested call is keyed by.
            param_bound_args: self
                .param_bound_args
                .iter()
                .map(|(&k, supplied)| {
                    let supplied = supplied
                        .iter()
                        .map(|(b, v)| (*b, subst.apply_value(b.name, v, ev)))
                        .collect();
                    (k, supplied)
                })
                .collect(),
        };
        out.settle_symbolic_dispatch(hir, ev);
        out
    }

    /// Dispatch each method call the template resolved to a trait but to no
    /// impl, because its receiver was a `where`-bound `Var` (`Tag::tag(x)` in
    /// `fn twice<T>(x: T) where T is Tag`). In this stamp the receiver's type
    /// is concrete, so coherence answers: the call gets the dispatch
    /// ([`GenericInst`]) and the result type the resolver gives it. A receiver
    /// still symbolic here keeps no dispatch, and lowering refuses the call.
    fn settle_symbolic_dispatch(&mut self, hir: &Body, ev: &StampEval<'_>) {
        let pending: Vec<ExprId> = self
            .resolved_method
            .keys()
            .filter(|id| !self.generic_insts.contains_key(id))
            .copied()
            .collect();
        for call in pending {
            let ExprKind::MethodCall {
                receiver,
                method,
                method_span,
                args,
            } = &hir.expr(call).kind
            else {
                continue;
            };
            let ty = |e: &ExprId| self.types.get(e).cloned().unwrap_or(Ty::Unknown);
            let recv_ty = ty(receiver);
            if !matches!(recv_ty, Ty::Nominal { .. }) {
                continue;
            }
            let arg_tys: Vec<Ty> = args.iter().map(ty).collect();
            let (resolution, _) = crate::method_call::resolve_method_call(
                &recv_ty,
                *method,
                args.len() + 1,
                &arg_tys,
                ev.cx.coherence,
                ev.cx.trait_methods,
                &[],
                &ev.cx,
                *method_span,
            );
            let crate::method_call::MethodResolution::Resolved {
                impl_id: Some(impl_id),
                impl_args,
                ret,
                ..
            } = resolution
            else {
                continue;
            };
            let operands: Vec<Ty> = arg_tys.into_iter().chain([recv_ty]).collect();
            if let Some(dispatch) = crate::impl_inst::impl_dispatch(
                impl_id,
                *method,
                (&impl_args, &operands),
                ev.signatures,
                ev.cx.interner,
            ) {
                self.generic_insts.insert(call, dispatch);
                self.types.insert(call, ret);
            }
        }
    }

    /// Ruling 3 — the view one **bound stamp** lowers with: each bound-free
    /// parameter in `bounds` retyped to the caller's argument type, at its
    /// local and at every reference to it in `hir`, and each
    /// [`BoundRead::Param`] off it settled to the [`BoundRead::Folded`] number
    /// that type carries.
    ///
    /// Retyping the references, not only the reads, is what lets a template
    /// pass its parameter on: inside the copy the argument is `List<byte, 8>`,
    /// so a nested call to another template is stamped from it in turn.
    ///
    /// # Panics
    /// Only if `hir` holds more than `u32::MAX` expressions, which no
    /// [`ExprId`](ck_hir::ExprId) can index.
    #[must_use]
    pub fn bound_stamped(mut self, hir: &Body, bounds: &[(LocalId, Ty)]) -> TypeckResults {
        let bound_of = |local: LocalId| bounds.iter().find(|(l, _)| *l == local).map(|(_, t)| t);
        for (local, ty) in bounds {
            // The slot stays priced at its runtime shape
            // (`bound_free_params`): one frame for every copy, as `ckc sizes`
            // reports it for the template.
            self.locals.insert(*local, ty.clone());
        }
        for (idx, expr) in hir.iter().enumerate() {
            if let ExprKind::Ref(Resolution::Local(local)) = expr.kind
                && let Some(ty) = bound_of(local)
            {
                let id = ck_hir::ExprId(u32::try_from(idx).expect("ck_types: ExprId fits in u32"));
                self.types.insert(id, ty.clone());
            }
        }
        for read in self.bound_reads.values_mut() {
            if let BoundRead::Param { local, name } = *read
                && let Some(value) = bound_of(local).and_then(|ty| value_arg(ty, name))
            {
                *read = BoundRead::Folded(value);
            }
        }
        self
    }

    /// The view one stamp of a `fn` whose signature reads bounds off its
    /// parameters lowers with: every [`ConstValue::Param`] in a recorded type
    /// replaced by the value `value_of` gives it, each read of one
    /// ([`BoundRead::Sig`]) settled to that number, and each value this body
    /// passes on to another such call settled too, so the nested stamp is
    /// keyed by a number. A bound `value_of` does not answer stays as it was,
    /// and lowering refuses it rather than guess.
    #[must_use]
    pub fn param_stamped(
        mut self,
        value_of: &dyn Fn(&ParamBound) -> Option<ConstValue>,
    ) -> TypeckResults {
        let map = |t: &Ty| map_param_bounds(t, value_of);
        for ty in self.types.values_mut().chain(self.locals.values_mut()) {
            *ty = map(ty);
        }
        for inst in self.generic_insts.values_mut() {
            inst.args = inst.args.iter().map(map).collect();
        }
        for read in self.bound_reads.values_mut() {
            if let BoundRead::Sig(bound) = *read
                && let Some(ConstValue::Int(v)) = value_of(&bound)
            {
                *read = BoundRead::Folded(v);
            }
        }
        for supplied in self.param_bound_args.values_mut() {
            for (_, value) in supplied.iter_mut() {
                if let ConstValue::Param(bound) = value
                    && let Some(settled) = value_of(bound)
                {
                    *value = settled;
                }
            }
        }
        self
    }
}
