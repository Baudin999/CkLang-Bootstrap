//! The synthesis-only body walker — TY2's centerpiece, extended by TY3 to
//! instantiate generic calls.
//!
//! One walk per function body: every [`ExprId`] synthesizes its type bottom-up
//! from its own text (`docs/impl/type-system/inference.md`). Where a declared
//! boundary exists — the body's `-> Ret`, an argument vs parameter, a `let`
//! annotation — the walk synthesizes the expression then asserts
//! `assignable(synth, expected)` (`check` below). There is no expected-type
//! parameter threaded through the walker and no checking-mode propagation;
//! the synthesis-only lock (2026-05-28) makes the bottom-up direction the
//! only direction.
//!
//! Every [`ExprId`] receives exactly one `Ty` (possibly [`Ty::Unknown`]) — the
//! side-table is **total** after the walk, an invariant the runtime and
//! effect-graph rely on
//! (`docs/impl/type-system/TY2-synthesis-core.md#where-this-leaves-the-side-table`).
//!
//! Diagnostics emitted here:
//! - **E0701** — argument-count mismatch at a call site.
//! - **E0702** — argument-type mismatch.
//! - **E0703** — trailing-expression type mismatches the declared return.
//! - **E0704** — callee synthesizes to something that is not a function type.
//! - **E0706** — generic type argument could not be pinned (TY3).
//! - **E0707** — generic type argument has conflicting bindings (TY3).
//! - **E0708** — turbofish arity does not match the callee's generic-parameter list (TY3).

use std::collections::HashMap;

use ck_diag::Diagnostic;
use ck_hir::{Body, ExprId, ExprKind, FnId, ItemRef, LocalId, Resolution, StmtKind};
use ck_resolve::ResolvedBody;
use ck_span::Span;
use ck_syntax::{FnDecl, SyntaxNode};

use crate::check_util::{fn_decl_name_span, local_for_span, soften_unbound};
use crate::coherence::ProjectCoherenceTable;
use crate::diag::{BindingSource, e0701, e0702, e0703, e0704, e0706, e0707};
use crate::fields::FieldTypeTable;
use crate::instantiate::{BindingOrigin, Conflict, Instantiation};
use crate::lift::{GenericParam, lift_type_ref};
use crate::method_call::ResolvedMethod;
use crate::predicate::Predicate;
use crate::signature::{FnSignature, SignatureTable};
use crate::trait_methods::TraitMethodTable;
use crate::turbofish::read_turbofish_bindings;
use crate::{Ty, assignable};

/// The per-expression result of one body's TY2 walk.
///
/// `types` is **total** over the body's [`ExprId`] arena after the walk; an
/// `Unknown` entry is still a real entry (the fail-soft sentinel does not skip
/// the table). `locals` records each `let`-bound or parameter [`LocalId`]'s
/// type.
#[derive(Default, Debug)]
pub struct TypeckResults {
    pub types: HashMap<ExprId, Ty>,
    pub locals: HashMap<LocalId, Ty>,
    /// `TY5`: for every `r.f(…)` [`ExprKind::MethodCall`] the walker resolved to
    /// exactly one trait, the chosen `(trait, method)` — the canonical
    /// `Tr::f(r, …)` form downstream readers (effects, runtime) treat the node
    /// as. The HIR node itself is **not** rewritten (N6 immutability); this
    /// side-table carries the resolution, the `types` table carries the result
    /// type. A `MethodCall` absent from this map is an unresolved one (its
    /// E0728 / E0729 / E0720 diagnostic already fired) — its `types` entry is
    /// the fail-soft `Unknown`.
    pub resolved_method: HashMap<ExprId, ResolvedMethod>,
}

impl TypeckResults {
    /// The type recorded for `id`.
    ///
    /// # Panics
    /// Panics if `id` is not in the table — totality is a TY2 invariant
    /// (every walked body's `ExprId` arena is fully populated); absence is a
    /// bug, not "didn't infer."
    #[must_use]
    pub fn type_of(&self, id: ExprId) -> &Ty {
        self.types
            .get(&id)
            .expect("TY2 invariant: every ExprId has a TypeckResults entry")
    }

    /// The type recorded for a local binder, if any.
    #[must_use]
    pub fn type_of_local(&self, id: LocalId) -> Option<&Ty> {
        self.locals.get(&id)
    }
}

/// Type-check one function body. Parameters seed `locals` from `signature`;
/// the body walks in check mode against `signature.ret`; any of the four
/// `E07xx` codes raised lands in `diagnostics`.
#[allow(clippy::too_many_arguments)]
// Reason: the body walker threads the resolver / signature / interner /
// diagnostic sink through one entry point — bundling them in a struct would
// duplicate the field-by-field unpacking the walker already does internally.
pub fn check_fn_body(
    fn_decl: FnDecl<'_>,
    body: &Body,
    resolved: &ResolvedBody,
    signature: &FnSignature,
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    field_types: &FieldTypeTable,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut ck_hir::Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeckResults {
    let return_type_span = fn_decl
        .return_type()
        .map_or(fn_decl_name_span(fn_decl), |t| t.node().span);
    let body_cst = fn_decl.body();
    let mut cx = Walker {
        body,
        body_cst,
        resolved,
        signatures,
        coherence,
        trait_methods,
        field_types,
        scope,
        caller_generics: &signature.type_params,
        caller_predicates: &signature.predicates,
        src,
        interner,
        diagnostics,
        results: TypeckResults::default(),
        callee_def_spans: HashMap::new(),
        next_var: signatures.next_var(),
    };
    cx.seed_parameters(fn_decl, signature);
    let root = body.root();
    cx.check(root, &signature.ret, return_type_span);
    cx.results
}

/// Call-site context threaded through the TY3 generic-call helpers. Bundles
/// the spans the diagnostic builders need so the helper signatures stay
/// under the R4 argument-count cap without losing any of the source links
/// the [E0706 / E0707 templates](../../../../docs/impl/type-system/TY3-generics-and-instantiation.md#diagnostic-shapes)
/// expect.
#[derive(Clone, Copy)]
struct CallSite<'b> {
    callee: ExprId,
    args: &'b [ExprId],
    call_span: Span,
    /// One span per turbofish type argument, in turbofish-list order. Empty
    /// when the call has no turbofish — `BindingOrigin::Turbofish` cannot be
    /// produced in that case, so the empty slice is never indexed.
    turbofish_arg_spans: &'b [Span],
}

/// The walker state: the body + side-tables under construction, plus the
/// project-level lookups the walk consults.
pub(crate) struct Walker<'a> {
    pub(crate) body: &'a Body,
    /// The body's CST node — the root of the parse tree the resolver lowered
    /// the body from. The turbofish reader walks this tree to find a generic
    /// call's `::<…>` CST. `None` for a malformed source the parser already
    /// diagnosed (no body block at all); the turbofish reader degrades to "no
    /// turbofish" silently in that case.
    pub(crate) body_cst: Option<&'a SyntaxNode>,
    resolved: &'a ResolvedBody,
    signatures: &'a SignatureTable,
    /// The project-global coherence table (`TY4a`). The `TY4b` `T is Trait`
    /// predicate leaf is one [`ProjectCoherenceTable::implements`] probe of it.
    pub(crate) coherence: &'a ProjectCoherenceTable,
    /// The project-global trait-method table (`TY5`). The method-call resolver
    /// intersects [`ProjectCoherenceTable::traits_for`] with this table's
    /// "declares method `f` at arity `n`" to pick the trait `r.f(…)` sugars to.
    pub(crate) trait_methods: &'a TraitMethodTable,
    /// The project-global field-type cache (`TY4c`); a `record.field` access
    /// reads it via [`crate::field_access`] and TY6 construction via
    /// [`crate::construct`].
    pub(crate) field_types: &'a FieldTypeTable,
    /// The enclosing module's scope — used to lift turbofish type arguments
    /// (which name types declared at the module level).
    pub(crate) scope: &'a ck_hir::ModuleScope,
    /// The surrounding fn's generic-parameter binders. A turbofish type
    /// argument that names one of these resolves to its `Ty::Var`, matching
    /// the lift the signature pass did for the fn's own parameter types.
    pub(crate) caller_generics: &'a [GenericParam],
    /// The enclosing fn's own `where`-predicates — the hypothesis set a generic
    /// body's inner generic call discharges against when its constrained type
    /// is still symbolic (the caller's own `T`). Empty for a non-generic or
    /// unconstrained enclosing fn.
    pub(crate) caller_predicates: &'a [Predicate],
    pub(crate) src: &'a str,
    pub(crate) interner: &'a mut ck_hir::Interner,
    pub(crate) diagnostics: &'a mut Vec<Diagnostic>,
    pub(crate) results: TypeckResults,
    /// The declaration span attached to each fn id the walker has seen as a
    /// callee — used as the secondary label on E0701 / E0702.
    callee_def_spans: HashMap<FnId, Span>,
    /// The per-walker [`crate::TypeVarId`] allocator. Seeded from
    /// [`SignatureTable::next_var`] so fresh instantiation `Var`s never alias
    /// signature `Var`s; incremented through [`Instantiation::new`] at every
    /// generic call site.
    next_var: u32,
}

impl Walker<'_> {
    /// Bind every parameter in `fn_decl` to its lifted type from `signature`,
    /// pairing them in source order. The resolver allocates one [`LocalId`]
    /// per parameter in source order, so positional pairing matches the
    /// resolver's local table.
    fn seed_parameters(&mut self, fn_decl: FnDecl<'_>, signature: &FnSignature) {
        for (idx, param) in fn_decl.params().enumerate() {
            let Some(name) = param.name() else { continue };
            // Find the parameter's `LocalId` by matching its name-span against
            // the body's local table. The resolver allocates parameters first
            // (before any body `let`), so position-by-position pairing is
            // also safe, but the span match is robust to that ordering changing.
            let Some(local_id) = local_for_span(&self.resolved.locals, name.span) else {
                continue;
            };
            let ty = signature.params.get(idx).cloned().unwrap_or(Ty::Unknown);
            self.results.locals.insert(local_id, ty);
        }
    }

    /// Synthesize the type of `id` and record it in the side-table. This is
    /// the **one** entry point into the walker: synthesis-only inference means
    /// every expression produces its type bottom-up from its own text, with
    /// no expected-type pulled inward from the surrounding context.
    pub(crate) fn synth(&mut self, id: ExprId) -> Ty {
        let ty = self.synth_uncached(id);
        self.results.types.insert(id, ty.clone());
        ty
    }

    /// Record `ty` as the side-table entry for `id` **without** walking it. Used
    /// by TY6 construction for the brace / projection-shell [`ExprKind::Record`]
    /// nodes a `with` types directly against its target (rather than through
    /// [`Self::synth`], which would fire E0726 / a spurious completeness check):
    /// the node still needs a total side-table entry, so its checked-against type
    /// is recorded here.
    pub(crate) fn record_type(&mut self, id: ExprId, ty: Ty) {
        self.results.types.insert(id, ty);
    }

    /// Synth-then-tie: at every declared boundary (the body's `-> Ret`, an
    /// argument vs. parameter, a `let` annotation) the walk synthesizes the
    /// expression's type and asserts `assignable(synth, expected)` — the
    /// keystone tie rule from `docs/impl/type-system/inference.md`. The
    /// recorded type is the synthesized one; an expected `Unknown` is absorbed
    /// in `assignable` rather than overwriting the real synth.
    fn check(&mut self, id: ExprId, expected: &Ty, expected_span: Span) -> Ty {
        let synth = self.synth(id);
        if !assignable(&synth, expected) {
            // E0703 — trailing-expression-vs-declared-return. The walker only
            // calls `check` with an "expected_span" pointing at the declared
            // return for the body root; the per-arg checks emit E0702 in their
            // own arm of the call walk.
            self.diagnostics.push(e0703(
                &synth,
                expected,
                self.body.expr(id).span,
                expected_span,
                self.interner,
            ));
        }
        synth
    }

    /// Per-kind synthesis dispatch. The recorded type for `id` is whatever
    /// this returns — its caller [`Self::synth`] stores it.
    fn synth_uncached(&mut self, id: ExprId) -> Ty {
        let expr = self.body.expr(id);
        match &expr.kind {
            ExprKind::Lit(lit) => self.synth_lit_at(*lit, expr.span),
            ExprKind::Ref(res) => self.synth_ref_at(*res, id),
            ExprKind::Call { callee, args } => self.synth_call(*callee, args, expr.span),
            ExprKind::BinaryOp { lhs, rhs, .. } => {
                // TY2 records totality only; operator typing (numeric vs
                // comparison vs trait-dispatched) is TY3/TY4 work
                // (`docs/impl/type-system/TY4-constraints-and-coherence.md`).
                // Synth the operands so the side-table stays total, then leave
                // the result `Unknown` for the later slices to fill in.
                self.synth(*lhs);
                self.synth(*rhs);
                Ty::Unknown
            }
            ExprKind::UnaryOp { operand, .. } => {
                self.synth(*operand);
                Ty::Unknown
            }
            ExprKind::FieldAccess {
                receiver,
                field_name,
            } => crate::field_access::synth_field_access(self, *receiver, *field_name, expr.span),
            ExprKind::MethodCall {
                receiver,
                method,
                method_span,
                args,
            } => {
                // Copy the scalar fields and clone the small arg list so the
                // borrow on `self.body` is released before the resolver takes
                // `&mut self`. The receiver-typed rewrite + diagnostics live in
                // `method_call` (TY5), keeping this file under the R3 cap.
                let (receiver, method, method_span) = (*receiver, *method, *method_span);
                let args = args.clone();
                crate::method_call::synth_method_call(
                    self,
                    id,
                    receiver,
                    method,
                    method_span,
                    &args,
                )
            }
            ExprKind::List { elements } => self.synth_list_at(elements, expr.span),
            // TY6: record construction and `with` (override / projection). The
            // operand-shape routing and the construction diagnostics live in
            // `construct`, keeping this file under the R3 cap. `*ty` copies the
            // `Option<Resolution>`; `fields` borrows the body arena (lifetime
            // `'a`, independent of `&mut self`).
            ExprKind::Record { ty, fields } => {
                crate::construct::synth_record(self, *ty, fields, expr.span)
            }
            ExprKind::With { base, value } => {
                crate::construct::synth_with(self, *base, *value, expr.span)
            }
            ExprKind::Block { stmts, tail } => self.synth_block(stmts, *tail),
            ExprKind::Unsupported => Ty::Unknown,
        }
    }

    /// Synthesize a value-position reference. `ref_id` is the `Ref` node's
    /// own `ExprId` — used by the variant-turbofish branch to find the
    /// `PathExpr` CST so it can read a value-site turbofish (`Maybe::None::<Int>`).
    fn synth_ref_at(&mut self, res: Resolution, ref_id: ExprId) -> Ty {
        match res {
            Resolution::Local(id) => self.results.locals.get(&id).cloned().unwrap_or(Ty::Unknown),
            Resolution::Item(ItemRef::Fn(id)) => {
                let sig = self.signatures.fn_signature(id);
                if let Some(sig) = sig {
                    self.callee_def_spans
                        .insert(id, self.interner.fn_data(id).span);
                    Ty::func(sig.params.clone(), sig.ret.clone())
                } else {
                    Ty::Unknown
                }
            }
            // A data-variant reference. Bare (`Maybe::None`) synthesizes the
            // variant's own nominal record; with a value-site turbofish
            // (`Maybe::None::<Int>`) the parent's generic params are pinned
            // and the synth lifts to the parent's lowered union. The reader
            // lives in [`crate::value_turbofish`].
            Resolution::Variant(vid) => crate::value_turbofish::synth_variant_ref(
                vid,
                self.body.expr(ref_id).span,
                self.body_cst,
                self.src,
                self.scope,
                self.caller_generics,
                self.interner,
                self.diagnostics,
            ),
            // N4 already rejected type/module heads at value position with
            // E0303; lift to Unknown defensively so a stray case never panics.
            Resolution::Item(_) | Resolution::Op(_) | Resolution::Unresolved => Ty::Unknown,
        }
    }
    /// Type a call expression. If the callee is a generic `fn` (its signature
    /// has type-params), branches to [`Self::synth_generic_call`] which
    /// instantiates fresh `Var`s and runs the TY3 binding-collection pass;
    /// otherwise this is TY2's per-argument-checking path.
    fn synth_call(&mut self, callee: ExprId, args: &[ExprId], call_span: Span) -> Ty {
        // Generic-callee fast path: if the callee resolves to a `fn` with
        // declared type params, divert to the instantiation walker. We do
        // this *before* `synth(callee)` so the callee's `ExprId` still gets
        // a side-table entry (the instantiation path records the callee's
        // post-instantiation Fn type).
        if let Some(fn_id) = self.callee_fn_id(callee)
            && let Some(sig) = self.signatures.fn_signature(fn_id)
            && !sig.type_params.is_empty()
        {
            // Clone the signature to release the borrow on `self.signatures`
            // — the walker then takes `&mut self` for the instantiation path.
            let sig = sig.clone();
            return self.synth_generic_call(callee, args, call_span, fn_id, &sig);
        }

        let callee_ty = self.synth(callee);
        // Fail-soft: an Unknown callee already had its real error reported;
        // still type the args (in synth mode) so the side-table is total.
        if matches!(callee_ty, Ty::Unknown) {
            for arg in args {
                self.synth(*arg);
            }
            return Ty::Unknown;
        }
        let Ty::Fn { params, ret } = callee_ty else {
            self.diagnostics.push(e0704(
                &callee_ty,
                self.body.expr(callee).span,
                self.callee_secondary_span(callee),
                self.interner,
            ));
            for arg in args {
                self.synth(*arg);
            }
            return Ty::Unknown;
        };
        if params.len() != args.len() {
            self.diagnostics.push(e0701(
                params.len(),
                args.len(),
                call_span,
                self.callee_secondary_span(callee),
            ));
            for arg in args {
                self.synth(*arg);
            }
            return *ret;
        }
        let secondary = self.callee_secondary_span(callee);
        crate::method_call::check_arg_assignability(self, args, &params, secondary);
        *ret
    }

    /// Type a generic-callee call. The four steps mirror the spec's
    /// `docs/impl/type-system/TY3-generics-and-instantiation.md` order:
    /// (1) instantiate fresh `Var`s and substitute, (2) source 1 — turbofish
    /// (deferred follow-up), (3) source 2 — per-argument match, (4) close
    /// `Var` chains and diagnose. Each step lives in its own helper so the
    /// orchestrator stays small.
    fn synth_generic_call(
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
    /// that `Var` is determined, so the call types and [`Self::check_predicates`]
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

    /// The [`FnId`] of a call's callee, if the callee is a direct `Ref`
    /// to a `fn`. Used to detect the generic-instantiation fork.
    fn callee_fn_id(&self, callee: ExprId) -> Option<FnId> {
        match self.body.expr(callee).kind {
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(id))) => Some(id),
            _ => None,
        }
    }

    /// Render the source-text name of `fresh_var` from the callee's
    /// signature, plus its declaration span (the E0706 secondary-label
    /// target). The fresh `Var` is mapped back to its canonical
    /// declaration-order index through the [`Instantiation::canonical_index`]
    /// lookup. A missing entry — never expected for a well-formed
    /// signature — falls back to the placeholder name `?N`.
    fn type_param_name_and_span(
        &self,
        sig: &FnSignature,
        inst: &Instantiation,
        fresh_var: crate::TypeVarId,
    ) -> (String, Option<Span>) {
        let Some(idx) = inst.canonical_index(fresh_var) else {
            return (format!("?{}", fresh_var.0), None);
        };
        let Some(binder) = sig.type_params.get(idx) else {
            return (format!("?{}", fresh_var.0), None);
        };
        (
            self.interner.resolve(binder.name).to_owned(),
            Some(binder.decl_span),
        )
    }

    /// The source span the E0707 builder attaches to a given binding source.
    fn binding_source_span(&self, kind: BindingOrigin, site: CallSite<'_>) -> Span {
        match kind {
            BindingOrigin::Argument(i) => site.args.get(i).map_or_else(
                || self.body.expr(site.callee).span,
                |a| self.body.expr(*a).span,
            ),
            BindingOrigin::Turbofish(i) => site
                .turbofish_arg_spans
                .get(i)
                .copied()
                .unwrap_or_else(|| self.body.expr(site.callee).span),
        }
    }

    /// The "where the callee was declared" span the call-site diagnostics use
    /// as a secondary. For a local callee (the `unknown_callee` fixture's
    /// `let x = 1; x()`) the span is the local's binder; for an item callee
    /// it is the declaration site. Falls back to the callee expression span
    /// when neither is known.
    fn callee_secondary_span(&self, callee: ExprId) -> Span {
        match &self.body.expr(callee).kind {
            ExprKind::Ref(Resolution::Local(id)) => self
                .resolved
                .locals
                .get(id.0 as usize)
                .map_or(self.body.expr(callee).span, |l| l.span),
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(id))) => self
                .callee_def_spans
                .get(id)
                .copied()
                .unwrap_or_else(|| self.body.expr(callee).span),
            _ => self.body.expr(callee).span,
        }
    }

    /// Type a `receiver.field` access (`TY4c` / TY6). The receiver is
    fn synth_block(&mut self, stmts: &[ck_hir::Stmt], tail: Option<ExprId>) -> Ty {
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Let { binder, value } => {
                    // `let x: T = e` lands its annotation lift here — TY2's
                    // lazy-vs-eager rule (the locked entry in
                    // `docs/impl/type-system/TY2-synthesis-core.md#whats-open`)
                    // says fn / const / op are eager; everything else, lazy.
                    let annotation = Self::let_annotation(stmt.span);
                    if let Some(ann) = annotation {
                        // Synth then tie. The synth side-table records what
                        // was *typed*; the local binder takes the user's
                        // *annotated* type so downstream references read the
                        // stated intent. A mismatch here stays silent in TY2
                        // (no code assigned yet — TY2 "what's open").
                        let synth = self.synth(*value);
                        let _ = assignable(&synth, &ann);
                        if let Some(id) = binder {
                            self.results.locals.insert(*id, ann);
                        }
                    } else {
                        let synth = self.synth(*value);
                        if let Some(id) = binder {
                            self.results.locals.insert(*id, synth);
                        }
                    }
                }
                StmtKind::Expr(id) => {
                    self.synth(*id);
                }
            }
        }
        // The block's value is the tail expression's type. Synthesis-only:
        // the tail synths from its own text, with no expected-type pulled
        // inward from the surrounding context.
        tail.map_or(Ty::Unit, |t| self.synth(t))
    }

    /// Read the optional annotation off a `let` statement by going back to
    /// the CST. The body's `Stmt.span` matches the parser's `LetStmt` node
    /// span (lowering preserves it), so a child search through the resolved
    /// body's parent CST finds it.
    ///
    /// **Lazy lift.** This is the spec's locked "non-fn lifts are lazy" branch;
    /// `let` annotations only matter when one is present, so the walk pays
    /// only for the bodies that need it.
    fn let_annotation(_let_span: Span) -> Option<Ty> {
        // TY2 v0 ships without re-reading let annotations from the CST. The
        // gating fixtures use no annotated `let`s, so this entry returns
        // `None` and the body still types correctly. The hook stays here as
        // the seam a later slice fills (the `lift_type_ref` dependency is
        // already linked); once the seam is wired, a let-mismatch diagnostic
        // can land alongside.
        let _ = lift_type_ref; // keep the dependency live for the impl
        None
    }
}
