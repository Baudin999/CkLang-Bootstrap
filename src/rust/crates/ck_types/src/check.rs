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

use std::collections::{HashMap, HashSet};

use ck_diag::Diagnostic;
use ck_hir::{Body, ExprId, ExprKind, FnId, ItemRef, LocalId, Resolution};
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
use crate::receive_set::ReceiveSetTable;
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

    /// LC6 — a **substituted view** of these results: every recorded type
    /// (expressions, locals, and the type arguments of nested
    /// [`GenericInst`]s) with `subst`'s `Var`s rewritten to their pinned
    /// types. This is the whole of template stamping's type work: a generic
    /// body is checked ONCE against its closed template (its params typed as
    /// its own canonical `Var`s), and each monomorphized copy lowers with
    /// this deterministic rewrite — no re-inference, no solving (plan.md §5).
    #[must_use]
    pub fn substituted(&self, subst: &[(crate::TypeVarId, Ty)]) -> TypeckResults {
        let sub = |t: &Ty| crate::instantiate::subst_vars(t, subst);
        TypeckResults {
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
        }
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
    receive_sets: &ReceiveSetTable,
    spawn_sigs: &crate::SpawnSigTable,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut ck_hir::Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeckResults {
    let return_type_span = fn_decl
        .return_type()
        .map_or(fn_decl_name_span(fn_decl), |t| t.node().span);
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
        receive_sets,
        spawn_sigs,
        scope,
        &signature.type_params,
        &signature.predicates,
        signature.ret.clone(),
        return_type_span,
        src,
        interner,
        diagnostics,
    );
    cx.seed_parameters(fn_decl, signature);
    let root = body.root();
    cx.check(root, &signature.ret, return_type_span);
    cx.results
}

/// Type-check a **non-`fn` slot body** — an actor's `spawn` slot (the
/// TY2-actor-extension entry, LC1). A slot is not a `fn`: it has no parameters,
/// no generic binders, and no lifted [`FnSignature`], so this is the mechanical
/// no-`FnDecl` form of [`check_fn_body`] — the same [`Walker`] with an empty
/// caller context, synthesizing the body root so the side-table is total.
///
/// Because no signature exists, the walker's return surface is [`Ty::Unknown`]
/// (`assignable` absorbs it): the slot's declared `-> Ret` boundary is **not**
/// asserted here — lifting a slot signature is a later `ck_types` slice. Every
/// in-body diagnostic (call arity/type, field access, match) fires exactly as
/// in a `fn` body.
///
/// `state_seeds` (`MA3c-2a`) carries the enclosing actor's state-field
/// declared types keyed by name-token span ([`crate::actor_state_seeds`]);
/// they are seeded onto the item-scope locals before the walk, so a bare
/// state-field read synthesizes its declared type instead of the fail-soft
/// `Unknown`.
#[allow(clippy::too_many_arguments)]
// Reason: mirrors `check_fn_body`'s irreducible input set minus the decl /
// signature a slot does not have — the resolver output, the five project
// tables, the source, scope, interner, and the diagnostic sink — plus the
// MA3c-2a state seeds.
pub fn check_slot_body(
    body: &Body,
    body_cst: Option<&SyntaxNode>,
    resolved: &ResolvedBody,
    state_seeds: &[(Span, Ty)],
    signatures: &SignatureTable,
    coherence: &ProjectCoherenceTable,
    trait_methods: &TraitMethodTable,
    const_eval: &crate::ConstEvalBodies,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
    receive_sets: &ReceiveSetTable,
    spawn_sigs: &crate::SpawnSigTable,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut ck_hir::Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeckResults {
    let root_span = body.expr(body.root()).span;
    let mut cx = Walker::new(
        body,
        body_cst,
        resolved,
        signatures,
        coherence,
        trait_methods,
        const_eval,
        field_types,
        payload_types,
        receive_sets,
        spawn_sigs,
        scope,
        &[],
        &[],
        Ty::Unknown,
        root_span,
        src,
        interner,
        diagnostics,
    );
    crate::actor_state::seed_state_fields(&cx.resolved.locals, &mut cx.results, state_seeds);
    cx.synth(body.root());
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
    signatures: &'a SignatureTable,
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
    /// The project-global receive-set table (`MA2c`); the `.send` arm of the
    /// method-call walk reads it via [`crate::actor_send`] to check a
    /// message's type against the target actor's declared `receive<T>` set.
    pub(crate) receive_sets: &'a ReceiveSetTable,
    /// The project-global `spawn`-slot parameter table — the arg-check
    /// substrate for `<Actor>::spawn(args)`. Read by [`crate::actor_spawn`].
    pub(crate) spawn_sigs: &'a crate::SpawnSigTable,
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
}

impl<'a> Walker<'a> {
    /// Construct a fresh body walker — shared by [`check_fn_body`] (fn generics
    /// as caller context) and `field_defaults` (empty caller context).
    #[allow(clippy::too_many_arguments)]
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
        receive_sets: &'a ReceiveSetTable,
        spawn_sigs: &'a crate::SpawnSigTable,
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
            receive_sets,
            spawn_sigs,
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
            // `<Actor>::spawn(args)` — the producer of a `Ty::Actor`. The
            // target actor path is manifest-read off the CST, lifted to
            // `Actor<T>`, and the args checked against its `spawn` slot; the
            // arm lives in `actor_spawn` (the `.send` consumer's mirror),
            // keeping this file under the R3 cap. `args` is cloned so the
            // `self.body` borrow releases before the walk takes `&mut self`.
            ExprKind::Spawn { args } => {
                let args = args.clone();
                crate::actor_spawn::synth_actor_spawn(self, expr.span, &args)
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
        // TY8: `Panic::raise(…)` breaks the stack — no `Fn` signature to route
        // through (effect-op signatures unlifted), result is `Nothing`.
        if crate::panic_raise::callee_is_raise(self, callee) {
            return crate::panic_raise::synth_panic_raise(self, callee, args);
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

        // `data`-constructor typing: a **called** payload-bearing variant
        // (`Maybe::Some(42)`) synthesizes its constructor
        // `Fn(payload…) -> ParentUnion` from the declaration
        // (`crate::variant_ctor`), then rides the ordinary arity / argument
        // checks below. A payload-free variant returns `None` here and keeps
        // the bare-value path (nominal callee ⇒ E0704 — a bare variant is a
        // value, not a call). Recorded via `record_type`, not `synth`: callee
        // position is the one place a variant ref means its constructor.
        let callee_ty = match self
            .callee_variant_id(callee)
            .and_then(|vid| crate::variant_ctor::synth_variant_ctor(self, vid, callee))
        {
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

    /// The variant [`ck_hir::TypeId`] of a call's callee, if the callee is a
    /// direct `Ref` to a `data` variant. Detects the constructor-typing fork
    /// ([`crate::variant_ctor`]), the variant sibling of [`Self::callee_fn_id`].
    fn callee_variant_id(&self, callee: ExprId) -> Option<ck_hir::TypeId> {
        match self.body.expr(callee).kind {
            ExprKind::Ref(Resolution::Variant(id)) => Some(id),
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
            _ => self.body.expr(callee).span,
        }
    }
}
