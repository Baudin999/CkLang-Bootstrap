//! TY3 generic-call instantiation — the body walker's fork for a call whose
//! callee is a generic `fn`. Split out of [`crate::check`] (which keeps the
//! per-kind synthesis dispatch and the non-generic call path) so both files
//! stay under the R3 per-file line cap, mirroring [`crate::method_call`] /
//! [`crate::match_check`] / [`crate::construct`].
//!
//! The four steps mirror the spec's
//! `docs/impl/type-system/TY3-generics-and-instantiation.md` order:
//! (1) instantiate fresh `Var`s and substitute, (2) source 1 — turbofish,
//! (3) source 2 — per-argument structural match, (4) close `Var` chains and
//! diagnose. Each step is its own method on the shared [`Walker`].

use ck_hir::FnId;
use ck_span::Span;

use crate::check::{CallSite, Walker};
use crate::check_util::soften_unbound;
use crate::diag::{BindingSource, e0701, e0702, e0706, e0707};
use crate::instantiate::{BindingOrigin, Conflict, Instantiation};
use crate::signature::FnSignature;
use crate::turbofish::read_turbofish_bindings;
use crate::{Ty, assignable};
use ck_hir::ExprId;

impl Walker<'_> {
    /// Type a generic-callee call. Each of the four steps lives in its own
    /// helper so the orchestrator stays small.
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

        let mut conflicts: Vec<Conflict> = Vec::new();
        // Turbofish runs first — pre-fills the binding map positionally.
        let turbofish_arg_spans = read_turbofish_bindings(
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
            &mut conflicts,
        );
        let arg_tys = self.collect_arg_bindings(args, &params, &mut inst, &mut conflicts);
        inst.close_var_chains();

        let site = CallSite {
            callee,
            args,
            call_span,
            turbofish_arg_spans: &turbofish_arg_spans,
        };
        self.report_generic_conflicts(sig, &inst, &conflicts, site);
        self.report_generic_unbound(sig, &inst, fn_id, call_span);
        self.check_args_post_subst(callee, args, &arg_tys, &params, &inst);
        // TY4b: every `where`-predicate of the callee, evaluated against the
        // now-closed instantiation. Runs after `close_var_chains` so each
        // constrained `Var` reads its final concrete (or symbolic-caller-`Var`)
        // binding (`docs/impl/type-system/TY4-constraints-and-coherence.md#pass-ordering-with-ty3`).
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

        inst.apply(&ret_template)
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

    /// Synthesize each argument expression (recording its side-table entry)
    /// and collect bindings from the structural match against the
    /// (substituted) parameter type. Returns the synthesized argument types
    /// so the later post-substitution E0702 check reads the same values.
    fn collect_arg_bindings(
        &mut self,
        args: &[ExprId],
        params: &[Ty],
        inst: &mut Instantiation,
        conflicts: &mut Vec<Conflict>,
    ) -> Vec<Ty> {
        let mut arg_tys: Vec<Ty> = Vec::with_capacity(args.len());
        for (idx, arg) in args.iter().enumerate() {
            let arg_ty = self.synth(*arg);
            inst.collect_from_match(
                &arg_ty,
                &params[idx],
                BindingOrigin::Argument(idx),
                conflicts,
            );
            arg_tys.push(arg_ty);
        }
        arg_tys
    }

    /// Emit one **E0707** per binding conflict the collection accumulated.
    /// Each conflict carries the two sources that disagreed — rendered as
    /// the two secondaries — and the type variable that could not be
    /// uniformly pinned.
    fn report_generic_conflicts(
        &mut self,
        sig: &FnSignature,
        inst: &Instantiation,
        conflicts: &[Conflict],
        site: CallSite<'_>,
    ) {
        for conflict in conflicts {
            let (var_name, _) = self.type_param_name_and_span(sig, inst, conflict.var);
            self.diagnostics.push(e0707(
                &var_name,
                &conflict.a,
                BindingSource {
                    kind: conflict.a_origin,
                    span: self.binding_source_span(conflict.a_origin, site),
                },
                &conflict.b,
                BindingSource {
                    kind: conflict.b_origin,
                    span: self.binding_source_span(conflict.b_origin, site),
                },
                site.call_span,
                self.interner,
            ));
        }
    }

    /// Emit one **E0706** per fresh type-variable left unbound after every
    /// source ran and `Var → Var` chains were closed. The secondary span
    /// points at the binder's declaration in the callee header.
    ///
    /// A slot whose closed binding is one of the **enclosing fn's own** type
    /// parameters is *not* unbound — it is pinned symbolically to the caller's
    /// `T` (the hypothesis-discharge case, `docs/impl/type-system/TY4-constraints-and-coherence.md#predicate-hypothesis-discharge--the-where-bound-carries-through-the-body`).
    /// TY3 alone flags it because the chain bottomed out at a `Var`; `TY4b` knows
    /// that `Var` is determined, so the call types and the predicate check
    /// discharges its bounds against the caller's `where`-clause.
    fn report_generic_unbound(
        &mut self,
        sig: &FnSignature,
        inst: &Instantiation,
        fn_id: FnId,
        call_span: Span,
    ) {
        for var in inst.unbound() {
            if let Some(Ty::Var(endpoint)) = inst.binding_of(var)
                && self.caller_generics.iter().any(|p| p.var == endpoint)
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

    /// Apply the resolved bindings to each parameter, then check each
    /// argument against the substituted form. A residual `Var` (an unbound
    /// slot) soften-to-`Unknown` so `assignable`'s short-circuit suppresses
    /// the cascading E0702 — the canonical diagnostic is the E0706 already
    /// emitted by [`Self::report_generic_unbound`].
    fn check_args_post_subst(
        &mut self,
        callee: ExprId,
        args: &[ExprId],
        arg_tys: &[Ty],
        params: &[Ty],
        inst: &Instantiation,
    ) {
        for (idx, arg) in args.iter().enumerate() {
            let final_param = inst.apply(&params[idx]);
            let arg_ty = &arg_tys[idx];
            let softened = soften_unbound(&final_param);
            if !assignable(arg_ty, &softened) {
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
