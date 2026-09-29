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
//! - **E0706** — generic type argument could not be pinned (TY3; since LC6
//!   the turbofish is the only pin — arguments never bind, plan.md §5).
//! - **E0708** — turbofish arity does not match the callee's generic-parameter list (TY3).
//!
//! (**E0707** — conflicting bindings — retired with LC6: one positional
//! binding source cannot conflict with itself.)

use std::collections::{BTreeSet, HashMap, HashSet};

use ck_diag::Diagnostic;
use ck_hir::{Body, ExprId, ExprKind, FnId, ItemRef, LocalId, Resolution, TraitId};
use ck_resolve::ResolvedBody;
use ck_span::Span;
use ck_syntax::{FnDecl, SyntaxNode};

use crate::check_util::{fn_decl_name_span, local_for_span};
use crate::coherence::ProjectCoherenceTable;
use crate::construct;
use crate::diag::{e0701, e0704};
use crate::fields::FieldTypeTable;
use crate::instantiate::Instantiation;
use crate::lift::GenericParam;
use crate::method_call::ResolvedMethod;
use crate::payload::PayloadTypeTable;
use crate::predicate::Predicate;
use crate::signature::{FnSignature, SignatureTable};
use crate::trait_methods::TraitMethodTable;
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
    /// The [`LocalId`]s that may be a `with mut` **rebind** target: every
    /// `let mut x = e` binder and every actor `state` field. A `with mut` on a
    /// target NOT in this set is **E0746** (`construct::synth_with_mut`). The
    /// lowering pass lowers the two members by DIFFERENT laws (owner ruling,
    /// 2026-07-18 option b): an actor `state` field is a `Store` into the state
    /// region (memory — `ck_lower::state_lower`); a `let mut` local is a REGISTER
    /// value threaded through block params (ALU, no memory —
    /// `ck_lower::mut_lower`). A plain `let` / parameter is absent.
    /// `docs/syntax.md` · "Mutation: `with` and `with mut`".
    pub mut_locals: HashSet<LocalId>,
    /// The settled scalar-leaf snapshot (`slice_primitives` Step 3): every
    /// declared leaf's `TypeId → LeafRepr` plus the well-known `Bool` /
    /// default-int ids, captured from the interner when the walk starts. The
    /// lowering pass reads it (through the `Body` it builds) so every
    /// scalar→Cranelift decision is a function of the repr, never a name.
    pub leaf_reprs: ck_hir::LeafReprs,
    /// `TY5`: for every `r.f(…)` [`ExprKind::MethodCall`] the walker resolved to
    /// exactly one trait, the chosen `(trait, method)` — the canonical
    /// `Tr::f(r, …)` form downstream readers (effects, runtime) treat the node
    /// as. The HIR node itself is **not** rewritten (N6 immutability); this
    /// side-table carries the resolution, the `types` table carries the result
    /// type. A `MethodCall` absent from this map is an unresolved one (its
    /// E0728 / E0729 / E0720 diagnostic already fired) — its `types` entry is
    /// the fail-soft `Unknown`.
    pub resolved_method: HashMap<ExprId, ResolvedMethod>,
    /// LC6: for every generic call whose type parameters were **all pinned**
    /// (manifest-only — the turbofish; arguments never pin, plan.md §5), the
    /// closed instantiation, keyed by the **callee** `Ref`'s [`ExprId`]. A
    /// concrete pin records the concrete `Ty`; a symbolic caller-binder pin
    /// (`inner::<T>(x)` inside `fn outer<T>`) records that caller's
    /// `Ty::Var`, substituted by the monomorphizer when the caller's own
    /// stamp is lowered. A call with any unpinned parameter has no entry
    /// (its E0706 already fired).
    pub generic_insts: HashMap<ExprId, GenericInst>,
    /// The **impl twin** of [`Self::generic_insts`]: every `(trait, concrete
    /// head args)` this body's resolved method calls instantiated — the
    /// monomorphisation a generic `impl` head undergoes, which until now was
    /// computed and thrown away.
    ///
    /// `method_call::capture_and_subst` already binds `sa = 4` from `String<4>`
    /// against `impl Concat<String<sa>, String<sb>, String<sa + sb>>` and
    /// const-evaluates the output head to the exact `String<6>`; it then used
    /// that substitution once, to type the call, and dropped it. A row here is
    /// that substitution's result: the trait's type parameters in declaration
    /// order, every one concrete.
    ///
    /// A **set**, keyed by the instantiation itself rather than by call site:
    /// two `a.concat(b)` calls at the same widths are ONE instantiation, and
    /// what is wanted downstream is the instantiations a program contains, not
    /// how often each was written. `BTreeSet`, so the sweep order is the same in
    /// every process (`ProjectCoherenceTable::traits_for` carries the
    /// measurement of what a hash sweep costs here).
    ///
    /// NOTHING reads this yet — dispatch is unchanged and the coherence key is
    /// still wildcarded. It exists so that minting a size row per impl
    /// instantiation has a source that was recorded by the walk that knew the
    /// answer, rather than re-derived by a second one.
    pub impl_insts: BTreeSet<ImplInst>,
    /// Chapter 5 ruling 3: every `x.size`-shaped read the walker resolved to a
    /// VALUE PARAMETER of `x`'s type, keyed by the `FieldAccess`. Lowering
    /// reads only this table, so a read no stamp settled is refused there,
    /// never guessed ([`crate::BoundRead`]).
    pub bound_reads: HashMap<ExprId, crate::BoundRead>,
    /// The parameters' [`LocalId`]s in declaration order (`None` for one the
    /// resolver bound no local for): where a bound stamp writes its argument
    /// types ([`Self::bound_stamped`]).
    pub param_locals: Vec<Option<LocalId>>,
    /// Each bound-free parameter's local, mapped to its type's runtime shape
    /// (`List`'s `(| position, len |)`): the slot the frame holds, because
    /// the caller's plex holds the elements ([`Self::frame_slots`]).
    pub bound_free_params: HashMap<LocalId, Ty>,
    /// Each call to a `fn` whose signature bounds a type by a parameter,
    /// keyed by the callee: the value this call supplied for each bound
    /// (`crate::param_bound`). A stamp's key reads it.
    pub param_bound_args: HashMap<ExprId, Vec<(crate::ParamBound, crate::ConstValue)>>,
}

/// One `impl` head's closed instantiation at a resolved method call — the impl
/// twin of [`GenericInst`].
///
/// `Ord` is derived so [`TypeckResults::impl_insts`] can be an ordered set; the
/// order is a canonical sort key, never a ranking (the same rule [`Ty`]'s own
/// `Ord` carries).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct ImplInst {
    /// The trait whose impl was instantiated.
    pub trait_id: TraitId,
    /// The trait's type parameters, in declaration order
    /// (`TraitMethodSig::type_param_vars`), bound to what this call site made
    /// them: an **input** parameter to the concrete operand that filled it, an
    /// **output-only** parameter to the impl head's result with its size
    /// arithmetic const-evaluated (`String<sa + sb>` ⇒ `String<6>`).
    ///
    /// May still carry a `Ty::Var` — a symbolic `where T is Trait` receiver has
    /// no impl to bind against — or a fail-soft `Ty::Unknown` where the capture
    /// conflicted. Recorded honestly rather than filtered: a row that cannot be
    /// sized is a fact about the program, not a row to hide.
    pub args: Vec<Ty>,
}

/// One generic call's closed instantiation (LC6): the generic `fn` it targets
/// and its type arguments in declaration order — the deterministic
/// template-stamping key the driver's monomorphizer consumes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GenericInst {
    /// The generic `fn` the call targets.
    pub fn_id: FnId,
    /// The pinned type arguments, in the callee's declaration order. May
    /// contain the **caller's** own `Ty::Var`s (symbolic pins) inside a
    /// generic body; fully concrete once the caller's stamp substitutes them.
    pub args: Vec<Ty>,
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

    /// This body's **frame slots**, in [`LocalId`] order: every local the walk
    /// bound, parameters included (a parameter IS a local — `check_fn_body`
    /// seeds the binder set from the signature, so one list covers both terms).
    ///
    /// The input to [`crate::frame_layout`], and the ONE place the ordering is
    /// decided: [`Self::locals`] is a hash map, and both readers — the `ckc
    /// sizes` fold and the emit path's frame reconciliation — must place slot
    /// `i` at the same offset or they are not talking about the same frame.
    #[must_use]
    pub fn frame_slots(&self) -> Vec<Ty> {
        // A bound-free parameter's slot is its runtime shape (ruling 2).
        let mut slots: Vec<(LocalId, &Ty)> = self
            .locals
            .iter()
            .map(|(i, t)| (*i, self.bound_free_params.get(i).unwrap_or(t)))
            .collect();
        slots.sort_by_key(|(id, _)| id.0);
        slots.into_iter().map(|(_, ty)| ty.clone()).collect()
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
    const_eval: &crate::ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    seat_types: &crate::SeatTypes,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut ck_hir::Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeckResults {
    crate::param_bound::refuse_fn_value_binders(fn_decl, src, diagnostics);
    let return_type_span = fn_decl
        .return_type()
        .map_or(fn_decl_name_span(fn_decl), |t| t.node().span);
    // The body sees the signature's parameters as well as its `<…>` binders:
    // `let out: List<Int, count> = [];` names the parameter `count`.
    let generics = [signature.type_params.as_slice(), &signature.param_binders].concat();
    let mut cx = Walker::new(
        body,
        fn_decl.body(),
        resolved,
        signatures,
        coherence,
        trait_methods,
        const_eval,
        field_types,
        payload_types,
        seat_types,
        scope,
        &generics,
        &signature.predicates,
        signature.ret.clone(),
        return_type_span,
        src,
        interner,
        diagnostics,
    );
    cx.named_bounds = signature.named_bounds();
    cx.seed_parameters(fn_decl, signature);
    let root = body.root();
    cx.check(root, &signature.ret, return_type_span);
    cx.results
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
    pub(crate) resolved: &'a ResolvedBody,
    pub(crate) signatures: &'a SignatureTable,
    /// The project-global coherence table (`TY4a`). The `TY4b` `T is Trait`
    /// predicate leaf is one [`ProjectCoherenceTable::implements`] probe of it.
    pub(crate) coherence: &'a ProjectCoherenceTable,
    /// The project-global trait-method table (`TY5`). The method-call resolver
    /// intersects [`ProjectCoherenceTable::traits_for`] with this table's
    /// "declares method `f` at arity `n`" to pick the trait `r.f(…)` sugars to.
    pub(crate) trait_methods: &'a TraitMethodTable,
    /// The const-eval body provider — the lowered impl / floor bodies the
    /// method-call resolver folds a size-generic impl head's result arithmetic
    /// through (`String<sa + sb>` → `String<6>`, OQ#25).
    pub(crate) const_eval: &'a crate::ConstEvalBodies,
    /// The project-global field-type cache (`TY4c`); a `record.field` access
    /// reads it via [`crate::field_access`] and TY6 construction via
    /// [`crate::construct`].
    pub(crate) field_types: &'a FieldTypeTable,
    /// The project-global variant-payload cache (`TY7`); a `match` arm's
    /// variant pattern reads it via [`crate::match_check`] to type its
    /// payload binders (`Maybe::Some(s)` ⇒ `s: Int`).
    pub(crate) payload_types: &'a PayloadTypeTable,
    /// The driver-settled **type seats** of the §2a-generated routing text
    /// ([`crate::SeatTypes`]): span-keyed expressions the checker records at
    /// their seated type — "the record IS its base word". Empty for every
    /// ordinary body.
    pub(crate) seat_types: &'a crate::SeatTypes,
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
    /// The enclosing fn's declared `or`-surface and the span of its `-> Ret`
    /// annotation. Every `return expr;` checks against this (TY8 / E0722 /
    /// E0723), the same surface the body root's trailing expression checks
    /// against. A body with no declared return type carries `Ty::Unit`; the
    /// `field_defaults` walker (no enclosing fn) carries `Ty::Unknown`, which
    /// `assignable` absorbs — a `return` cannot appear in a field initializer.
    pub(crate) return_ty: Ty,
    pub(crate) return_ty_span: Span,
    pub(crate) interner: &'a mut ck_hir::Interner,
    pub(crate) diagnostics: &'a mut Vec<Diagnostic>,
    pub(crate) results: TypeckResults,
    /// The declaration span attached to each fn id the walker has seen as a
    /// callee — used as the secondary label on E0701 / E0702.
    pub(crate) callee_def_spans: HashMap<FnId, Span>,
    /// The per-walker [`crate::TypeVarId`] allocator. Seeded from
    /// [`SignatureTable::next_var`] so fresh instantiation `Var`s never alias
    /// signature `Var`s; incremented through [`Instantiation::new`] at every
    /// generic call site.
    pub(crate) next_var: u32,
    /// The bounds the enclosing signature reads off its own parameters: the
    /// values a stamp of this `fn` fixes, so the body may pass them on as
    /// known (`crate::param_bound`).
    pub(crate) named_bounds: Vec<crate::ParamBound>,
}

impl<'a> Walker<'a> {
    /// Construct a fresh body walker — shared by [`check_fn_body`] (fn generics
    /// as caller context) and `field_defaults` (empty caller context).
    #[allow(clippy::too_many_arguments)]
    // Reason: the constructor is the one seam where every project-global
    // table, the caller context, and the two mutable sinks meet; each input is
    // stored 1:1 into a named field, so a bundle would just duplicate
    // `Walker` itself.
    pub(crate) fn new(
        body: &'a Body,
        body_cst: Option<&'a SyntaxNode>,
        resolved: &'a ResolvedBody,
        signatures: &'a SignatureTable,
        coherence: &'a ProjectCoherenceTable,
        trait_methods: &'a TraitMethodTable,
        const_eval: &'a crate::ConstEvalBodies,
        field_types: &'a FieldTypeTable,
        payload_types: &'a PayloadTypeTable,
        seat_types: &'a crate::SeatTypes,
        scope: &'a ck_hir::ModuleScope,
        caller_generics: &'a [GenericParam],
        caller_predicates: &'a [Predicate],
        return_ty: Ty,
        return_ty_span: Span,
        src: &'a str,
        interner: &'a mut ck_hir::Interner,
        diagnostics: &'a mut Vec<Diagnostic>,
    ) -> Self {
        let next_var = signatures.next_var();
        Walker {
            body,
            body_cst,
            resolved,
            signatures,
            coherence,
            trait_methods,
            const_eval,
            field_types,
            payload_types,
            seat_types,
            scope,
            caller_generics,
            caller_predicates,
            return_ty,
            return_ty_span,
            src,
            diagnostics,
            results: TypeckResults {
                leaf_reprs: interner.settle_leaf_reprs(),
                ..TypeckResults::default()
            },
            interner,
            callee_def_spans: HashMap::new(),
            next_var,
            named_bounds: Vec::new(),
        }
    }
}

impl Walker<'_> {
    /// Bind every parameter in `fn_decl` to its lifted type from `signature`,
    /// pairing them in source order. The resolver allocates one [`LocalId`]
    /// per parameter in source order, so positional pairing matches the
    /// resolver's local table.
    fn seed_parameters(&mut self, fn_decl: FnDecl<'_>, signature: &FnSignature) {
        for (idx, param) in fn_decl.params().enumerate() {
            // Find the parameter's `LocalId` by matching its name-span against
            // the body's local table. The resolver allocates parameters first
            // (before any body `let`), so position-by-position pairing is
            // also safe, but the span match is robust to that ordering changing.
            let local = param
                .name()
                .and_then(|name| local_for_span(&self.resolved.locals, name.span));
            self.results.param_locals.push(local);
            let Some(local_id) = local else { continue };
            let ty = signature.params.get(idx).cloned().unwrap_or(Ty::Unknown);
            if let Some(shape) =
                crate::bound_free::runtime_shape(&ty, self.field_types, self.interner)
            {
                self.results.bound_free_params.insert(local_id, shape);
            }
            self.results.locals.insert(local_id, ty);
        }
    }

    /// Synthesize the type of `id` and record it in the side-table. This is
    /// the **one** entry point into the walker: synthesis-only inference means
    /// every expression produces its type bottom-up from its own text, with
    /// no expected-type pulled inward from the surrounding context.
    pub(crate) fn synth(&mut self, id: ExprId) -> Ty {
        // A driver-settled TYPE SEAT (`crate::SeatTypes` — the §2a-generated
        // routing text's "the record IS its base word" identity) overrides the
        // ordinary synthesis for exactly the marked span: the expression is
        // recorded at its seated type, so the data-last coherence dispatch and
        // the argument tie both read the seat. Empty table = every ordinary
        // body, byte-identical.
        if !self.seat_types.is_empty()
            && let Some(ty) = self.seat_types.seated(self.body.expr(id).span).cloned()
        {
            self.results.types.insert(id, ty.clone());
            return ty;
        }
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
            // The walker only calls `check` with an `expected_span` pointing at
            // the declared return for the body root, so this is the return
            // boundary: a `T or E…` tail returned against a surface it is not a
            // sub-union of is the caller-must-consume E0723; any other mismatch
            // is the ordinary trailing-expr E0703. The per-arg checks emit their
            // own E0702 / E0723 in the call walk.
            self.diagnostics.push(crate::diag::return_mismatch(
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
            // Type-algebra `and` / `or` (WORDS, grammar) — `Bool` operands +
            // result. Every other operator is a `MethodCall` (trait-dispatched).
            &ExprKind::TypeLogic { op, lhs, rhs } => self.synth_type_logic(op, lhs, rhs),
            // Value-logical `&&` / `||` (SYMBOLS) — `Bool` operands + result
            // (E0741), identical to the operators they replace.
            &ExprKind::ShortCircuit {
                then_is_rhs,
                lhs,
                rhs,
            } => self.synth_short_circuit(then_is_rhs, lhs, rhs),
            // Type-algebra `not` (the WORD) — a `Bool` operand, result `Bool`.
            &ExprKind::TypeNeg { operand } => {
                let operand_ty = self.synth(operand);
                self.require_bool_operand("not", &operand_ty, operand);
                crate::scalar::bool_ty(self.interner)
            }
            // TY7: a value-position type test (`x is T` / `x is not T`)
            // synthesizes `Bool`. Its narrowing effect on the continuation is
            // applied by the recognizer at the block / `Assert::guard` level
            // (`crate::narrow`), not here; this arm only types the test value
            // (totality) and the test itself.
            &ExprKind::TypeTest { value, .. } => {
                self.synth(value);
                crate::scalar::bool_ty(self.interner)
            }
            // The general postfix coercion `value::Type` (§1b) — `check_lit`.
            &ExprKind::Coerce { value } => self.synth_coerce_at(value, expr.span),
            ExprKind::FieldAccess {
                receiver,
                field_name,
            } => crate::field_access::synth_field_access(self, id, *receiver, *field_name),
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
                let ty = crate::method_call::synth_method_call(
                    self,
                    id,
                    receiver,
                    method,
                    method_span,
                    &args,
                );
                // A prefix operator over a known operand must fit its own type.
                match args.as_slice() {
                    [] => self.refuse_unfit_negation(method, receiver, ty, expr.span),
                    _ => ty,
                }
            }
            ExprKind::List { elements } => self.synth_list_at(elements, expr.span),
            // The structural `Tuple` literal synthesizes `(| T1, T2 |)` over its
            // components' types, in order (labels are cosmetic — identity is
            // positional). Typed in `check_lit`, keeping this file under the cap.
            ExprKind::Tuple { components } => self.synth_tuple_at(components),
            &ExprKind::Index { receiver, index } => self.synth_index_at(receiver, index),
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
            // MA3c-2a `with mut`: mutation, not a value — typed in `construct`.
            &ExprKind::WithMut { target, value } => construct::synth_with_mut(self, target, value),
            ExprKind::Block { stmts, tail } => self.synth_block(stmts, *tail),
            // TY7: `match` typing, exhaustiveness, and per-arm narrowing live
            // in `match_check`, keeping this file under the R3 cap. `*scrutinee`
            // copies the id; `arms` borrows the body arena (lifetime `'a`,
            // independent of `&mut self`).
            ExprKind::Match { scrutinee, arms } => {
                crate::match_check::synth_match(self, *scrutinee, arms, expr.span)
            }
            &ExprKind::While {
                condition, body, ..
            } => crate::loops::synth_while(self, condition, body),
            ExprKind::For {
                pattern,
                iterable,
                body,
            } => crate::loops::synth_for(self, pattern, *iterable, *body),
            &ExprKind::Range { start, end, .. } => {
                crate::loops::synth_range_value(self, start, end, expr.span)
            }
            // `<Actor>::spawn(args)` is now an ordinary `Call` (`spawn`
            // de-keyworded; the slot is an ordinary fn — the slot-fn law), so it
            // type-checks against the slot's lifted signature through the normal
            // call path. No bespoke `Spawn` arm.
            ExprKind::Lambda { params, body } => {
                crate::lambda::synth_lambda(self, params, *body, expr.span)
            }
            ExprKind::Unsupported => Ty::Unknown,
        }
    }

    /// Synthesize a type-algebra `and` / `or` (the WORD connectives): both
    /// operands `Bool`, result `Bool` (E0741 otherwise). Grammar, not a trait
    /// operator — the narrowing effect on the continuation is applied by the
    /// recognizer (`crate::narrow`), not here.
    fn synth_type_logic(&mut self, op: ck_hir::LogicOp, lhs: ExprId, rhs: ExprId) -> Ty {
        let sym = match op {
            ck_hir::LogicOp::And => "and",
            ck_hir::LogicOp::Or => "or",
        };
        let l = self.synth(lhs);
        let r = self.synth(rhs);
        self.require_bool_operand(sym, &l, lhs);
        self.require_bool_operand(sym, &r, rhs);
        crate::scalar::bool_ty(self.interner)
    }

    /// Synthesize a value-logical `&&` / `||` short-circuit: both operands
    /// `Bool`, result `Bool` (E0741 otherwise) — the exact typing the operators
    /// it replaced carried. `then_is_rhs` distinguishes `&&` (`true`) from `||`
    /// (`false`) only for the diagnostic's operator symbol.
    fn synth_short_circuit(&mut self, then_is_rhs: bool, lhs: ExprId, rhs: ExprId) -> Ty {
        let sym = if then_is_rhs { "&&" } else { "||" };
        let l = self.synth(lhs);
        let r = self.synth(rhs);
        self.require_bool_operand(sym, &l, lhs);
        self.require_bool_operand(sym, &r, rhs);
        crate::scalar::bool_ty(self.interner)
    }

    /// Enforce a value-logical operand's `Bool` type (B6a, E0741) — fail-soft on
    /// `Unknown` (`assignable` absorbs it), as the `while` Bool check (E0732).
    fn require_bool_operand(&mut self, operator: &str, operand_ty: &Ty, operand: ExprId) {
        let bool_ty = crate::scalar::bool_ty(self.interner);
        if !crate::assignable(operand_ty, &bool_ty) {
            let span = self.body.expr(operand).span;
            let d = crate::diag::e0741(operator, operand_ty, span, self.interner);
            self.diagnostics.push(d);
        }
    }

    /// Synthesize a value-position reference. `ref_id` is the `Ref` node's
    /// own `ExprId` — used by the variant-turbofish branch to find the
    /// `PathExpr` CST so it can read a value-site turbofish (`Maybe::None::<Int>`).
    fn synth_ref_at(&mut self, res: Resolution, ref_id: ExprId) -> Ty {
        match res {
            // A bare local reference synthesizes its declared type; a value
            // turbofish (`i::<f32>`) on a float local pins a width conversion
            // (A4), so the reference types as the target width. The reader
            // lives in [`crate::value_turbofish`].
            Resolution::Local(id) => {
                let local_ty = self.results.locals.get(&id).cloned().unwrap_or(Ty::Unknown);
                crate::value_turbofish::synth_local_ref(
                    local_ty,
                    self.body.expr(ref_id).span,
                    self.body_cst,
                    self.src,
                    self.scope,
                    self.caller_generics,
                    self.interner,
                    self.diagnostics,
                )
            }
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
            // lives in [`crate::value_turbofish`]. A payload-bearing variant
            // in **callee position** never reaches here — `synth_call`
            // intercepts it with its constructor type ([`crate::variant_ctor`]).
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
            // A module `const` reference synthesizes its DECLARED type (the
            // signature pass lifted every ascription). A `const` is manifest,
            // so the reference is typed exactly as the literal the driver folds
            // it to would be — an operator on it selects the same impl.
            Resolution::Item(ItemRef::Const(id)) => self
                .signatures
                .const_type(id)
                .cloned()
                .unwrap_or(Ty::Unknown),
            // An operation reference is typed by the operation's declared
            // signature, whichever provider services it (`docs/10-effects.md`).
            Resolution::Op(op) => self.signatures.op_signature(op).map_or(Ty::Unknown, |sig| {
                Ty::func(sig.params.clone(), sig.ret.clone())
            }),
            // N4 already rejected type/module heads at value position with
            // E0303; lift to Unknown defensively so a stray case never panics.
            Resolution::Item(_) | Resolution::Unresolved => Ty::Unknown,
        }
    }
    /// Type a call expression. If the callee is a generic `fn` (its signature
    /// has type-params), branches to [`Self::synth_generic_call`] which
    /// instantiates fresh `Var`s and runs the TY3 binding-collection pass;
    /// otherwise this is TY2's per-argument-checking path.
    fn synth_call(&mut self, callee: ExprId, args: &[ExprId], call_span: Span) -> Ty {
        // TY8: `Panic::raise(…)` breaks the stack — no `Fn` signature to route
        // through (effect-op signatures unlifted), result is `Nothing`.
        if crate::panic_raise::callee_is_raise(self, callee) {
            return crate::panic_raise::synth_panic_raise(self, callee, args);
        }
        if let ExprKind::Ref(Resolution::Op(op)) = self.body.expr(callee).kind {
            return self.synth_op_call(callee, op, args);
        }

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

        // Constructor typing: a **called** newtype name (`String((| pos, len |))`)
        // or `data` variant (`Maybe::Some(42)`) synthesizes its constructor type
        // from the declaration ([`crate::newtype_ctor::synth_call_ctor`], which
        // routes the two disjoint forks). Recorded via `record_type`, not
        // `synth`: callee position is the one place a type / variant ref means
        // its constructor. Any other callee (`fn`, local) keeps the bare-value
        // path.
        let callee_ty = match crate::newtype_ctor::synth_call_ctor(self, callee) {
            Some(ctor) => {
                self.record_type(callee, ctor.clone());
                ctor
            }
            None => self.synth(callee),
        };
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
        if params
            .iter()
            .chain([&*ret])
            .any(crate::param_bound::names_a_param_bound)
        {
            return self.synth_param_bound_call(callee, args, (&params, &ret), secondary);
        }
        crate::method_call::check_arg_assignability(self, args, &params, secondary);
        *ret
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
    pub(crate) fn type_param_name_and_span(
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

    /// The "where the callee was declared" span the call-site diagnostics use
    /// as a secondary. For a local callee (the `unknown_callee` fixture's
    /// `let x = 1; x()`) the span is the local's binder; for an item callee
    /// it is the declaration site. Falls back to the callee expression span
    /// when neither is known.
    pub(crate) fn callee_secondary_span(&self, callee: ExprId) -> Span {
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
            // A constructor call's "callee declared here" is the variant's
            // declaration inside its parent `data` (`crate::variant_ctor`).
            ExprKind::Ref(Resolution::Variant(id)) => self.interner.type_data(*id).span,
            ExprKind::Ref(Resolution::Op(id)) => self.interner.op_data(*id).span,
            _ => self.body.expr(callee).span,
        }
    }
}
