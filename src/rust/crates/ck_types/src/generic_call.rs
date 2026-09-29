//! TY3 generic-call instantiation — the body walker's fork for a call whose
//! callee is a generic `fn`. Split out of [`crate::check`] (which keeps the
//! per-kind synthesis dispatch and the non-generic call path) so both files
//! stay under the R3 per-file line cap, mirroring [`crate::method_call`] /
//! [`crate::match_check`] / [`crate::construct`].
//!
//! A type parameter is pinned by the turbofish, then by the arguments (R11,
//! `redesign_lists.md`): each parameter type is matched against its
//! argument's, one direction (`crate::instantiate`). The steps: (1)
//! instantiate fresh `Var`s and substitute, (2) read the turbofish, (3)
//! synthesize the arguments once and pin what they reach, (4) diagnose what
//! nothing pinned (E0706), (5) check the arguments post-substitution, (6)
//! check the callee's `where`-predicates, and (7) record the closed
//! instantiation in the side-table ([`crate::GenericInst`]) — the fact the
//! LC6 monomorphizer stamps from.

use ck_hir::FnId;
use ck_span::Span;

use crate::check::Walker;
use crate::check_util::soften_unbound;
use crate::diag::{e0701, e0702, e0706};
use crate::instantiate::Instantiation;
use crate::signature::FnSignature;
use crate::turbofish::read_turbofish_bindings;
use crate::{GenericInst, Ty};
use ck_hir::ExprId;

impl Walker<'_> {
    /// Type a generic-callee call. Each step lives in its own helper so the
    /// orchestrator stays small.
    pub(crate) fn synth_generic_call(
        &mut self,
        callee: ExprId,
        args: &[ExprId],
        call_span: Span,
        fn_id: FnId,
        sig: &FnSignature,
    ) -> Ty {
        // synth_ref normally records the callee def span for E0701 / E0702;
        // we bypass it on the generic path, so do the same here.
        self.callee_def_spans
            .insert(fn_id, self.interner.fn_data(fn_id).span);

        let (mut inst, params, ret_template) = self.instantiate_signature(callee, sig);

        if params.len() != args.len() {
            return self.report_arity_and_apply(
                callee,
                args,
                call_span,
                params.len(),
                &inst,
                &ret_template,
            );
        }

        // The turbofish pins first, then the arguments (R11): each argument
        // is synthesized once, here, and what its type reaches of an open
        // parameter pins it.
        read_turbofish_bindings(
            self.body,
            self.body_cst,
            callee,
            fn_id,
            sig,
            self.src,
            self.scope,
            self.caller_generics,
            self.interner,
            self.diagnostics,
            &mut inst,
        );
        let arg_tys: Vec<Ty> = args.iter().map(|a| self.synth(*a)).collect();
        inst.pin_from_arguments(&params, &arg_tys);
        self.report_generic_unbound(sig, &inst, fn_id, call_span);
        self.record_instantiation(callee, fn_id, &inst);
        self.check_args_post_subst(callee, (args, &arg_tys), &params, &inst);
        // TY4b: every `where`-predicate of the callee, evaluated against the
        // final instantiation — a concrete pin looks its bound up, a symbolic
        // caller-binder pin discharges against the caller's `where`-clause
        // (`docs/impl/type-system/TY4-constraints-and-coherence.md#pass-ordering-with-ty3`).
        let env = crate::predicate_check::PredicateEnv {
            coherence: self.coherence,
            caller_generics: self.caller_generics,
            caller_predicates: self.caller_predicates,
            interner: self.interner,
        };
        crate::predicate_check::check_call_predicates(
            &env,
            sig,
            &inst,
            fn_id,
            call_span,
            self.diagnostics,
        );

        inst.close(&ret_template)
    }

    /// Build a fresh [`Instantiation`] for `sig` and substitute its canonical
    /// `Var`s into the signature's parameters and return type. Also records
    /// the callee's `ExprId` in the side-table as the (post-substitution)
    /// `Fn`-shape type so totality holds without a separate `synth(callee)`.
    fn instantiate_signature(
        &mut self,
        callee: ExprId,
        sig: &FnSignature,
    ) -> (Instantiation, Vec<Ty>, Ty) {
        let canon_vars = sig.type_param_vars();
        let inst = Instantiation::new(&canon_vars, &mut self.next_var);
        let params: Vec<Ty> = sig.params.iter().map(|p| inst.substitute(p)).collect();
        let ret_template = inst.substitute(&sig.ret);
        let callee_ty = Ty::func(params.clone(), ret_template.clone());
        self.results.types.insert(callee, callee_ty);
        (inst, params, ret_template)
    }

    /// Fire E0701 on a generic-call arity mismatch and apply whatever
    /// bindings *did* land before the arity check failed; arg expressions
    /// are still synthesized so the side-table stays total.
    fn report_arity_and_apply(
        &mut self,
        callee: ExprId,
        args: &[ExprId],
        call_span: Span,
        expected_arity: usize,
        inst: &Instantiation,
        ret_template: &Ty,
    ) -> Ty {
        self.diagnostics.push(e0701(
            expected_arity,
            args.len(),
            call_span,
            self.callee_secondary_span(callee),
        ));
        for arg in args {
            self.synth(*arg);
        }
        inst.apply(ret_template)
    }

    /// Emit one **E0706** per type parameter neither the turbofish nor an
    /// argument pinned — a parameter only the result names, with no turbofish.
    /// The secondary span points at the binder's declaration in the callee
    /// header.
    ///
    /// A slot pinned **symbolically** to one of the enclosing fn's own type
    /// parameters (`inner::<T>(x)` inside `fn outer<T>`) is *not* unbound —
    /// it is determined by the caller's `T` (the hypothesis-discharge case,
    /// `docs/impl/type-system/TY4-constraints-and-coherence.md#predicate-hypothesis-discharge--the-where-bound-carries-through-the-body`);
    /// `TY4b` then discharges its bounds against the caller's `where`-clause.
    fn report_generic_unbound(
        &mut self,
        sig: &FnSignature,
        inst: &Instantiation,
        fn_id: FnId,
        call_span: Span,
    ) {
        for var in inst.unbound() {
            if let Some(Ty::Var(endpoint)) = inst.binding_of(var)
                && self
                    .caller_generics
                    .iter()
                    .any(|p| p.var() == Some(endpoint))
            {
                continue;
            }
            let (param_name, param_decl_span) = self.type_param_name_and_span(sig, inst, var);
            let callee_name = self
                .interner
                .resolve(self.interner.fn_data(fn_id).name)
                .to_owned();
            let decl_span = param_decl_span.unwrap_or_else(|| self.interner.fn_data(fn_id).span);
            self.diagnostics
                .push(e0706(&param_name, &callee_name, call_span, decl_span));
        }
    }

    /// Record the call's closed instantiation against the callee's [`ExprId`]
    /// — the manifest fact the LC6 monomorphizer stamps a specialized copy
    /// from. Recorded only when **every** parameter is pinned: a concrete pin
    /// stays concrete, a symbolic caller-binder pin stays that caller's
    /// `Ty::Var` (the driver substitutes it when the *caller's* stamp is
    /// lowered). An unpinned slot records nothing — its E0706 already fired
    /// and the compile never reaches lowering.
    fn record_instantiation(&mut self, callee: ExprId, fn_id: FnId, inst: &Instantiation) {
        let mut args: Vec<Ty> = Vec::with_capacity(inst.fresh.len());
        for &fresh in &inst.fresh {
            match inst.binding_of(fresh) {
                Some(ty) => args.push(ty),
                None => return,
            }
        }
        self.results
            .generic_insts
            .insert(callee, GenericInst { fn_id, args });
    }

    /// Apply the resolved bindings to each parameter and check the argument's
    /// already-synthesized type against it. A residual `Var` (an unbound slot)
    /// softens to `Unknown` so `assignable`'s short-circuit suppresses the
    /// cascading E0702 — the canonical diagnostic is the E0706 already emitted
    /// by [`Self::report_generic_unbound`].
    fn check_args_post_subst(
        &mut self,
        callee: ExprId,
        (args, arg_tys): (&[ExprId], &[Ty]),
        params: &[Ty],
        inst: &Instantiation,
    ) {
        for (idx, (arg, arg_ty)) in args.iter().zip(arg_tys).enumerate() {
            let final_param = inst.apply(&params[idx]);
            let softened = soften_unbound(&final_param);
            if !crate::param_accepts(arg_ty, &softened) {
                self.diagnostics.push(e0702(
                    arg_ty,
                    &final_param,
                    self.body.expr(*arg).span,
                    self.callee_secondary_span(callee),
                    self.interner,
                ));
            }
        }
    }
}
