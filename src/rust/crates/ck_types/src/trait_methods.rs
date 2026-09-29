//! The project-global trait-method table — `TY5`'s front-loaded pass.
//!
//! Sibling to [`crate::build_coherence_table`] and [`crate::build_field_types`]:
//! a project-global, loader-agnostic, sequential pass run **before any body is
//! walked**. It collects every `trait`'s body method signatures into a
//! `TraitId → [TraitMethodSig]` map. Method-call sugar ([`crate::method_call`])
//! reads it to answer "does trait `Tr` declare a method named `m` with this
//! arity?" — the candidate filter that turns `r.f(…)` into `Tr::f(r, …)`.
//!
//! A trait method's receiver is its **final explicit parameter** (data-last;
//! inherent-impls-and-receiver-binding)
//! — CkLang has no privileged `self` (docs/traits.md,
//! the "every parameter is explicit" rule), so a call `r.f(args…)` desugars to
//! `Tr::f(args…, r)` and matches a method whose parameter list has
//! `args.len() + 1` entries (the call's explicit arguments, then the receiver).
//!
//! **The trailing-`T` rule (E0730).** The receiver binds the final parameter,
//! whose type must be the bare primary var `T`. A method that *has* a `T`-typed
//! parameter but not in final position (`fn wrong(t: T, s: String)`) clearly
//! means to be method-callable yet put the receiver in the wrong slot — a
//! declaration-time **E0730** ([`e0730`](crate::diag::e0730)). A method with no
//! `T` parameter is simply not `.`-callable, not an error.
//!
//! **Type-parameter binding (all N).** Parameter and return types lift against
//! a generic-binder map for **every** type parameter of the trait (`<T, U>` in
//! `trait Convert<T, U>`): a method type naming any of them (`fn into(t: T) ->
//! U`) lifts that position to a [`Ty::Var`], recorded in declaration order on
//! [`TraitMethodSig::type_param_vars`]. The resolver then binds them positionally
//! against the chosen `impl`'s type arguments — the **primary** (first) to the
//! receiver type, the rest to the impl head's remaining arguments — so
//! `c.into()` on a `Celsius` under `impl Convert<Celsius, Fahrenheit>` types
//! `Fahrenheit`, not the fail-soft `Unknown`. This is sound because the
//! strict-orphan rule gives exactly one `impl` per `(Trait, Type)`, so the
//! receiver type uniquely determines all of the trait's remaining parameters (no
//! turbofish needed; locked 2026-06-01). The candidate filter itself still
//! consults only the parameter **count**.

use std::collections::HashMap;

use ck_diag::Diagnostic;
use ck_hir::{Interner, Symbol, TraitId};
use ck_resolve::ProjectModuleTable;
use ck_span::Span;
use ck_syntax::{DeclHead, TypeParam, child_nodes};

use crate::coherence::lookup_trait;
use crate::diag::e0730;
use crate::lift::{GenericParam, lift_type_ref};
use crate::signature::ParsedModule;
use crate::{Ty, TypeVarId};

/// One trait method's lifted signature: its name (and the name's source span,
/// for `E0728` / `E0729`), its parameter types in order, and its return type.
/// The **receiver** is `params.last()` — the final explicit parameter (data-last).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TraitMethodSig {
    /// The method's interned name (`show` in `fn show(t: T) -> String`).
    pub name: Symbol,
    /// The source span of the method-name identifier — unused by the resolver
    /// (it underlines the *call*'s method name), kept for parity with the
    /// other declaration tables and any future "declared here" secondary label.
    pub name_span: Span,
    /// The method's parameter types, in source order. Its length is the arity
    /// the call's `args.len() + 1` must equal. A position naming the trait's
    /// primary type parameter is a [`Ty::Var`]\([`primary_var`](Self::primary_var)).
    /// Under data-last binding the **last** entry is the receiver slot and the
    /// leading entries are the call's explicit arguments.
    pub params: Vec<Ty>,
    /// The method's declared return type (`Unit` if it omits `-> Ret`). A `-> T`
    /// naming the trait's primary type parameter lifts to a [`Ty::Var`]; the
    /// resolver substitutes the receiver's type for it at the call site (`TY5`'s
    /// return-type-parameter binding), so `c.duplicate()` on a `Cat` types `Cat`.
    pub ret: Ty,
    /// The trait's primary type parameter (the `T` in `trait Show<T>`), as the
    /// [`Ty::Var`] [`params`](Self::params) / [`ret`](Self::ret) lift it to —
    /// `None` for a trait with no type parameter (a field-only or `<>` trait).
    /// The method-call resolver substitutes the receiver's type for this var.
    /// Always equals `type_param_vars.first()`.
    pub primary_var: Option<TypeVarId>,
    /// **Every** type parameter of the trait, in declaration order (`[T, U]` for
    /// `trait Convert<T, U>`), as the [`Ty::Var`]s the signature lifts them to.
    /// The method-call resolver binds these positionally against the chosen
    /// `impl`'s type arguments so a method returning a *non-primary* parameter
    /// (`fn into(t: T) -> U`) types concretely — `c.into()` on a `Celsius` with
    /// `impl Convert<Celsius, Fahrenheit>` types `Fahrenheit`, not the fail-soft
    /// `Unknown`. Generalizes [`primary_var`](Self::primary_var) from one to N.
    pub type_param_vars: Vec<TypeVarId>,
    /// The source span of the **receiver** parameter (the *last* parameter
    /// under data-last binding) — the secondary "parameter declared here" label
    /// on the **E0702** a method call whose receiver is not assignable to that
    /// parameter fires. Falls back to the method-name span for a param-less
    /// method (which never matches a `r.f(…)` call, so the fallback is never the
    /// label of a real diagnostic).
    pub recv_param_span: Span,
    /// The method's own `<…>` type binders (`Acc` in `reduce<Acc>`), whose
    /// variables its params and return name beside the trait's. A call's
    /// operands pin them (R11); one they do not reach is E0706 at the call.
    pub own_binders: Vec<GenericParam>,
}

/// The project-global trait-method cache: the method-signature list of every
/// `trait` in the build closure. Read-only after [`build_trait_methods`]
/// returns; the method-call resolver only ever looks up.
#[derive(Default, Debug)]
pub struct TraitMethodTable {
    methods: HashMap<TraitId, Vec<TraitMethodSig>>,
}

impl TraitMethodTable {
    /// A fresh, empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The method signatures declared by `trait_id`, in source order. Empty for
    /// a field-only trait or a trait this pass never saw.
    #[must_use]
    pub fn methods_of(&self, trait_id: TraitId) -> &[TraitMethodSig] {
        self.methods.get(&trait_id).map_or(&[], Vec::as_slice)
    }

    /// The method `trait_id` declares named `name` with exactly `arity`
    /// parameters, if one exists. `arity` is the call's `args.len() + 1` (the
    /// receiver occupies the final parameter slot, data-last).
    #[must_use]
    pub fn lookup(&self, trait_id: TraitId, name: Symbol, arity: usize) -> Option<&TraitMethodSig> {
        self.methods_of(trait_id)
            .iter()
            .find(|m| m.name == name && m.params.len() == arity)
    }

    /// Number of traits with at least one method registered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.methods.len()
    }

    /// Whether the table holds no traits.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.methods.is_empty()
    }

    /// Append one method signature under `trait_id` — a test-only constructor
    /// for cross-module tests (e.g. the coherence resolver tests) that cannot
    /// reach the private `methods` map directly.
    #[cfg(test)]
    pub(crate) fn insert_for_test(&mut self, trait_id: TraitId, sig: TraitMethodSig) {
        self.methods.entry(trait_id).or_default().push(sig);
    }
}

/// Walk every page's top-level `trait` declarations and collect each one's
/// method signatures into a [`TraitMethodTable`]. Mirrors
/// [`crate::build_coherence_table`]: one pass over all pages, resolving each
/// trait's name against its own module scope. A trait that resolves to no
/// `TraitId` (fail-soft, the resolver already diagnosed it) contributes nothing.
///
/// Returns the table plus the declaration-time **E0730** diagnostics — a method
/// whose primary-`T` receiver parameter is not in final position — collected as
/// each method is lifted (the trailing-`T` rule;
/// inherent-impls-and-receiver-binding · §1).
#[must_use]
pub fn build_trait_methods<'a>(
    pages: impl IntoIterator<Item = ParsedModule<'a>>,
    project: &ProjectModuleTable,
    interner: &mut Interner,
) -> (TraitMethodTable, Vec<Diagnostic>) {
    let mut table = TraitMethodTable::new();
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    // A monotonic counter for the type-variable ids the trait's primary type
    // parameter lifts to. The ids are local to this table — a method sig's
    // `Ty::Var` only appears in its own trait's signatures and is substituted
    // away by the resolver before it reaches the body type-world — so they
    // never need to agree with the per-fn vars the signature pass allocates.
    let mut next_var = 0u32;
    for page in pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        for node in child_nodes(page.tree) {
            if let Some(DeclHead::Trait(trait_decl)) = DeclHead::from_node(node) {
                let Some(name_tok) = trait_decl.name() else {
                    continue;
                };
                let Some(trait_id) = lookup_trait(name_tok, page.src, scope, interner) else {
                    continue;
                };
                // Bind *every* trait type parameter (`<T, U>` in
                // `Convert<T, U>`) to a fresh var so a method naming any of them
                // (`fn into(t: T) -> U`) lifts to `Ty::Var` rather than
                // `Unknown`; the resolver substitutes the chosen impl's type
                // arguments positionally. The first is the primary (receiver-
                // binding / E0730) parameter.
                let generic_params =
                    trait_type_params(trait_decl, page.src, interner, &mut next_var);
                let generics: &[GenericParam] = generic_params.as_slice();
                let type_param_vars: Vec<TypeVarId> = generic_params
                    .iter()
                    .filter_map(GenericParam::var)
                    .collect();
                let sigs: Vec<TraitMethodSig> = trait_decl
                    .methods()
                    .filter_map(|m| {
                        lift_method(
                            m,
                            (page.src, scope),
                            interner,
                            (generics, &type_param_vars),
                            &mut next_var,
                            &mut diagnostics,
                        )
                    })
                    .collect();
                // A field-only trait yields an empty list; record it anyway so a
                // later lookup short-circuits without re-deciding "seen or not".
                table.methods.entry(trait_id).or_default().extend(sigs);
            }
        }
    }
    (table, diagnostics)
}

/// Lift one trait-method `FnDecl` (a `TraitMethod` node projected as a
/// [`ck_syntax::FnDecl`]) into a [`TraitMethodSig`]. Parameter and return types
/// lift against `generics` — the trait's type parameters — and the method's own
/// `<…>` type binders (`reduce<Acc>`), each drawn from `next_var`, so a `-> T`
/// or an `init: Acc` lifts to its [`Ty::Var`]. The trait's are bound by the
/// selected impl, the method's own by the call's operands (R11,
/// `method_call::build_candidate`). A method missing its name token is skipped
/// — the parser already recovered it.
///
/// Under data-last binding the receiver is the **last** parameter, so its span
/// (for the E0702 secondary) is `params.last()`'s. The declaration-time
/// **E0730** check (trailing-`T` rule) fires here: a bare-`T` parameter that is
/// not in final position pushes a diagnostic onto `diagnostics`.
fn lift_method(
    method: ck_syntax::FnDecl<'_>,
    (src, scope): (&str, &ck_hir::ModuleScope),
    interner: &mut Interner,
    (trait_generics, type_param_vars): (&[GenericParam], &[TypeVarId]),
    next_var: &mut u32,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<TraitMethodSig> {
    // A trait method's `<…>` list binds types only, as a `fn`'s does: a value
    // binder is refused where it is declared (E0768) and binds nothing here.
    crate::param_bound::refuse_fn_value_binders(method, src, diagnostics);
    let own_binders: Vec<GenericParam> =
        crate::lift::binder_list(method.generic_params(), src, interner, next_var)
            .into_iter()
            .filter(|b| !b.is_value())
            .collect();
    let generics: Vec<GenericParam> = trait_generics.iter().chain(&own_binders).copied().collect();
    let generics = generics.as_slice();
    // The primary (receiver-binding / E0730) parameter is the first type
    // parameter; `None` for a trait with none.
    let primary_var = type_param_vars.first().copied();
    let name_tok = method.name()?;
    let name = interner.intern(name_tok.text(src));
    // Collect parameter types and capture each parameter's name + span in one
    // pass; the receiver slot (and its E0702 secondary label) is the *last*
    // parameter under data-last binding.
    let mut params: Vec<Ty> = Vec::new();
    let mut param_idents: Vec<ParamIdent> = Vec::new();
    for p in method.params() {
        let (text, span) = p.name().map_or((String::new(), name_tok.span), |n| {
            (n.text(src).to_owned(), n.span)
        });
        param_idents.push(ParamIdent { text, span });
        params.push(lift_type_ref(p.ty(), src, scope, interner, generics));
    }
    let recv_param_span = param_idents.last().map_or(name_tok.span, |p| p.span);
    if let Some(diag) = check_receiver_position(&params, &param_idents, type_param_vars) {
        diagnostics.push(diag);
    }
    let ret = lift_type_ref(method.return_type(), src, scope, interner, generics);
    Some(TraitMethodSig {
        name,
        name_span: name_tok.span,
        params,
        ret,
        primary_var,
        type_param_vars: type_param_vars.to_vec(),
        recv_param_span,
        own_binders,
    })
}

/// One parameter's source identifier and span, captured during the lift so the
/// E0730 check can name and underline a mis-placed receiver parameter.
struct ParamIdent {
    text: String,
    span: Span,
}

/// The declaration-time trailing-`T` check (**E0730**), scoped to **method-sugar
/// traits** (owner, 2026-07-17; `plan_traits §1a`). The rule exists for `.`-call
/// sugar — the receiver binds the final parameter, whose type must be the bare
/// subject var `T` — so it applies only to a trait whose method has **exactly one**
/// input-position type parameter (`Ord`, `Equals`, `Show`, the unary ops: one
/// primary-typed parameter, already last). A **multi-input operator trait**
/// (`Add<A, B, R>` and the rest of the §1a family — two-plus key-input positions)
/// is reached only through its positional operator desugar (`a + b` →
/// `Add::add(a, b)`), which has no receiver, so the last-slot requirement does
/// not apply — E0730 is scoped away and `fn add(a: A, b: B) -> R` is lawful.
///
/// For a one-input trait: if the single subject `T` exists but the **final**
/// parameter is not it, the receiver is misplaced — fire E0730 on the first such
/// parameter. A method naming **no** input type parameter is a legal non-method
/// (no receiver to misplace); a trailing `List<T>` is not the bare `T`, so only
/// the bare subject counts as the receiver slot.
fn check_receiver_position(
    params: &[Ty],
    param_idents: &[ParamIdent],
    type_param_vars: &[TypeVarId],
) -> Option<Diagnostic> {
    // The trait's type parameters that fill an input (parameter) position. Its
    // length is the trait's key-input arity: one → method-sugar (guarded);
    // two-plus → operator territory (exempt); zero → no receiver.
    let inputs: Vec<TypeVarId> = type_param_vars
        .iter()
        .copied()
        .filter(|&v| params.iter().any(|p| matches!(p, Ty::Var(x) if *x == v)))
        .collect();
    let [primary] = inputs.as_slice() else {
        return None;
    };
    let primary = *primary;
    let is_bare_t = |t: &Ty| matches!(t, Ty::Var(v) if *v == primary);
    // Well-formed data-last shape: the final parameter already *is* the subject.
    if params.last().is_some_and(&is_bare_t) {
        return None;
    }
    // The single subject `T` exists but the final parameter is not it: fire on
    // the first mis-placed subject parameter.
    let idx = params.iter().position(&is_bare_t)?;
    let ident = &param_idents[idx];
    Some(e0730(&ident.text, ident.span))
}

/// The trait's **type parameters** as a [`GenericParam`] map, in declaration
/// order (`[T, U]` for `trait Convert<T, U>`), skipping value parameters
/// (`size: Size`). Each draws a fresh [`TypeVarId`] from `next_var` so a method
/// naming any of them (`fn into(t: T) -> U`) lifts that position to a `Ty::Var`
/// the resolver later binds to the chosen impl's matching type argument. The
/// **first** entry is the primary (receiver-binding) parameter — the coherence
/// table keys on the implementing type, which is the first type argument, so the
/// receiver pins it; the rest are bound positionally from the impl head.
fn trait_type_params(
    trait_decl: ck_syntax::TraitDecl<'_>,
    src: &str,
    interner: &mut Interner,
    next_var: &mut u32,
) -> Vec<GenericParam> {
    trait_decl
        .generic_params()
        .into_iter()
        .filter(|p: &TypeParam<'_>| p.annotation().is_none())
        .map(|param| {
            let tok = param.name();
            let var = TypeVarId(*next_var);
            *next_var += 1;
            GenericParam::ty(interner.intern(tok.text(src)), var, tok.span)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::TraitData;
    use ck_span::{BytePos, FileId};

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(0))
    }

    #[test]
    fn lookup_matches_on_name_and_arity_only() {
        let mut interner = Interner::new();
        let show_name = interner.intern("Show");
        let show = interner.alloc_trait(TraitData {
            name: show_name,
            span: span(),
        });
        let show_method = interner.intern("show");
        let mut table = TraitMethodTable::new();
        // `Show` declares one method `show(t: T) -> String`: arity 1, ret String.
        table.methods.insert(
            show,
            vec![TraitMethodSig {
                name: show_method,
                name_span: span(),
                params: vec![Ty::Unknown],
                ret: Ty::nominal(ck_hir::TypeId(90), vec![]),
                primary_var: None,
                type_param_vars: vec![],
                recv_param_span: span(),
                own_binders: Vec::new(),
            }],
        );

        // Right name, right arity → found, with the recorded return type.
        let hit = table.lookup(show, show_method, 1).expect("method present");
        assert_eq!(hit.ret, Ty::nominal(ck_hir::TypeId(90), vec![]));
        // Right name, wrong arity (the receiver-only `show` takes 1 parameter,
        // so a call with one explicit arg would need arity 2) → no match.
        assert!(table.lookup(show, show_method, 2).is_none());
        // Unknown method name → no match.
        let beep = interner.intern("beep");
        assert!(table.lookup(show, beep, 1).is_none());
    }

    #[test]
    fn return_type_parameter_binds_to_the_receiver() {
        use crate::coherence::ProjectCoherenceTable;
        use crate::method_call::{MethodResolution, resolve_method_call};
        use crate::predicate::{Predicate, PredicateBound};

        let mut interner = Interner::new();
        let clone_name = interner.intern("Clone");
        let clone = interner.alloc_trait(TraitData {
            name: clone_name,
            span: span(),
        });
        let duplicate = interner.intern("duplicate");

        // `trait Clone<T> { fn duplicate(t: T) -> T }`: the primary type
        // parameter is `Ty::Var(7)`, and the method both takes and returns it.
        let primary = TypeVarId(7);
        let mut table = TraitMethodTable::new();
        table.methods.insert(
            clone,
            vec![TraitMethodSig {
                name: duplicate,
                name_span: span(),
                params: vec![Ty::Var(primary)],
                ret: Ty::Var(primary),
                primary_var: Some(primary),
                type_param_vars: vec![primary],
                recv_param_span: span(),
                own_binders: Vec::new(),
            }],
        );

        // A receiver `Ty::Var(99)` bound by `where R is Clone` — the symbolic
        // path, so no coherence row is consulted.
        let receiver = TypeVarId(99);
        let predicates = vec![Predicate {
            var: receiver,
            constrained_name: interner.intern("R"),
            bound: PredicateBound::Trait(clone),
            span: span(),
        }];
        let coherence = ProjectCoherenceTable::new();
        let const_eval = crate::ConstEvalBodies::new();
        let ev = crate::const_eval::ConstEvalCtx {
            coherence: &coherence,
            trait_methods: &table,
            interner: &interner,
            bodies: &const_eval,
        };
        let (resolution, _) = resolve_method_call(
            &Ty::Var(receiver),
            duplicate,
            1,
            &[],
            &coherence,
            &table,
            &predicates,
            &ev,
            span(),
        );

        // `-> T` must come back as the *receiver's* type (`Var(99)`), not the
        // trait's internal `Var(7)` and not the fail-soft `Unknown`.
        let MethodResolution::Resolved { trait_id, ret, .. } = resolution else {
            panic!("expected a resolved method");
        };
        assert_eq!(trait_id, clone);
        assert_eq!(ret, Ty::Var(receiver));
    }

    #[test]
    fn receiver_not_assignable_to_final_parameter_is_a_mismatch() {
        use crate::coherence::ProjectCoherenceTable;
        use crate::method_call::{MethodResolution, resolve_method_call};
        use crate::predicate::{Predicate, PredicateBound};

        let mut interner = Interner::new();
        let countable_name = interner.intern("Countable");
        let countable = interner.alloc_trait(TraitData {
            name: countable_name,
            span: span(),
        });
        let count = interner.intern("count");

        // `trait Countable<T> { fn count(label: String, n: Int) -> Int }`: under
        // data-last the receiver binds the *final* parameter (`n: Int`), a
        // concrete `Int` — not the primary type var.
        let primary = TypeVarId(3);
        let int_ty = Ty::nominal(ck_hir::TypeId(90), vec![]);
        let mut table = TraitMethodTable::new();
        table.methods.insert(
            countable,
            vec![TraitMethodSig {
                name: count,
                name_span: span(),
                params: vec![Ty::nominal(ck_hir::TypeId(90), vec![]), int_ty.clone()],
                ret: int_ty.clone(),
                primary_var: Some(primary),
                type_param_vars: vec![primary],
                recv_param_span: span(),
                own_binders: Vec::new(),
            }],
        );

        // A receiver `Ty::Var(99)` bound by `where R is Countable`, called with
        // one explicit arg (arity 2). Name + arity match, but `R` is not
        // assignable to the *final* `Int` receiver slot → E0702.
        let receiver = TypeVarId(99);
        let predicates = vec![Predicate {
            var: receiver,
            constrained_name: interner.intern("R"),
            bound: PredicateBound::Trait(countable),
            span: span(),
        }];
        let coherence = ProjectCoherenceTable::new();
        let const_eval = crate::ConstEvalBodies::new();
        let ev = crate::const_eval::ConstEvalCtx {
            coherence: &coherence,
            trait_methods: &table,
            interner: &interner,
            bodies: &const_eval,
        };
        let (resolution, _) = resolve_method_call(
            &Ty::Var(receiver),
            count,
            2,
            &[],
            &coherence,
            &table,
            &predicates,
            &ev,
            span(),
        );

        // The receiver is checked against the *last* parameter (`Int`), not the
        // first (`String`) — proof the data-last slot moved.
        let MethodResolution::ReceiverMismatch { expected, .. } = resolution else {
            panic!("expected a receiver mismatch, got a different resolution");
        };
        assert_eq!(expected, int_ty);
    }

    #[test]
    fn resolved_call_surfaces_the_substituted_leading_parameters() {
        use crate::coherence::ProjectCoherenceTable;
        use crate::method_call::{MethodResolution, resolve_method_call};
        use crate::predicate::{Predicate, PredicateBound};

        let mut interner = Interner::new();
        let pair_name = interner.intern("Pair");
        let pair = interner.alloc_trait(TraitData {
            name: pair_name,
            span: span(),
        });
        let join = interner.intern("join");

        // `trait Pair<T> { fn join(s: String, t: T) -> T }`: the leading param is
        // a concrete `String`, the final param is the bare-`T` receiver slot.
        let primary = TypeVarId(5);
        let mut table = TraitMethodTable::new();
        table.methods.insert(
            pair,
            vec![TraitMethodSig {
                name: join,
                name_span: span(),
                params: vec![Ty::nominal(ck_hir::TypeId(90), vec![]), Ty::Var(primary)],
                ret: Ty::Var(primary),
                primary_var: Some(primary),
                type_param_vars: vec![primary],
                recv_param_span: span(),
                own_binders: Vec::new(),
            }],
        );

        let receiver = TypeVarId(99);
        let predicates = vec![Predicate {
            var: receiver,
            constrained_name: interner.intern("R"),
            bound: PredicateBound::Trait(pair),
            span: span(),
        }];
        // `r.join("x")` on a `Var(99)` receiver: arity 2 (one explicit arg + the
        // receiver). The receiver binds the final bare-`T` slot, so it resolves;
        // the surfaced parameter list must carry the leading `String` to check
        // the explicit argument against, plus the substituted receiver slot.
        let coherence = ProjectCoherenceTable::new();
        let const_eval = crate::ConstEvalBodies::new();
        let ev = crate::const_eval::ConstEvalCtx {
            coherence: &coherence,
            trait_methods: &table,
            interner: &interner,
            bodies: &const_eval,
        };
        let (resolution, _) = resolve_method_call(
            &Ty::Var(receiver),
            join,
            2,
            &[],
            &coherence,
            &table,
            &predicates,
            &ev,
            span(),
        );

        let MethodResolution::Resolved { params, ret, .. } = resolution else {
            panic!("expected a resolved method");
        };
        assert_eq!(
            params,
            vec![Ty::nominal(ck_hir::TypeId(90), vec![]), Ty::Var(receiver)]
        );
        assert_eq!(ret, Ty::Var(receiver));
    }

    #[test]
    fn trait_value_parameter_is_not_a_type_binder() {
        // `trait Sized<T, size: Size>` (plan_parameters.md §6): the named
        // lowercase VALUE parameter is data on the declaration, never a type
        // binder — `trait_type_params` yields `[T]` only, with `T` primary.
        // (The value parameter's trait SEMANTICS — `Sized::size_of` as the
        // value-field role — are the traits slice's.)
        use ck_lex::lex;
        use ck_parser::parse;
        use ck_syntax::{DeclHead, child_nodes};

        let src = "mod M\ntrait Sized<T, size: Size> {\n  fn size_of(c: T) -> Size\n}\n";
        let out = parse(FileId(0), lex(FileId(0), src));
        assert!(
            out.diagnostics.is_empty(),
            "parse diags: {:?}",
            out.diagnostics
        );
        let mut interner = Interner::new();
        let decl = child_nodes(&out.tree)
            .find_map(|n| match DeclHead::from_node(n) {
                Some(DeclHead::Trait(t)) => Some(t),
                _ => None,
            })
            .expect("a trait decl in the fixture");
        let mut next_var = 0u32;
        let binders = trait_type_params(decl, src, &mut interner, &mut next_var);
        assert_eq!(
            binders.len(),
            1,
            "only `T` binds; `size: Size` is a value parameter"
        );
        assert_eq!(interner.resolve(binders[0].name), "T");
    }

    #[test]
    fn misplaced_primary_receiver_parameter_is_e0730() {
        // `fn wrong(t: T, s: String)`: a bare-`T` parameter exists but is not in
        // final position (the final is `String`), so the receiver `T` is
        // misplaced → E0730.
        let primary = TypeVarId(1);
        let params = vec![Ty::Var(primary), Ty::nominal(ck_hir::TypeId(90), vec![])];
        let idents = vec![
            ParamIdent {
                text: "t".to_owned(),
                span: span(),
            },
            ParamIdent {
                text: "s".to_owned(),
                span: span(),
            },
        ];
        let diag = check_receiver_position(&params, &idents, &[primary])
            .expect("a misplaced primary-`T` receiver fires E0730");
        assert_eq!(diag.code, "E0730");
    }

    #[test]
    fn multi_input_operator_trait_is_exempt_from_e0730() {
        // `trait Add<A, B, R> { fn add(a: A, b: B) -> R }` — A and B both fill an
        // input position (two-plus key inputs = operator territory, `plan_traits
        // §1a`), so the data-last trailing-`T` rule does not apply even though the
        // final param `b: B` is not the first subject `A`. P1: CLEAN.
        let (a, b, r) = (TypeVarId(0), TypeVarId(1), TypeVarId(2));
        let params = vec![Ty::Var(a), Ty::Var(b)];
        let idents = vec![
            ParamIdent {
                text: "a".to_owned(),
                span: span(),
            },
            ParamIdent {
                text: "b".to_owned(),
                span: span(),
            },
        ];
        assert!(check_receiver_position(&params, &idents, &[a, b, r]).is_none());
    }

    #[test]
    fn trailing_primary_and_no_primary_are_not_e0730() {
        let primary = TypeVarId(1);
        let idents = |n: usize| -> Vec<ParamIdent> {
            (0..n)
                .map(|_| ParamIdent {
                    text: "p".to_owned(),
                    span: span(),
                })
                .collect()
        };

        // `fn one(t: T)` — final param is the bare `T`: legal, no E0730.
        assert!(check_receiver_position(&[Ty::Var(primary)], &idents(1), &[primary]).is_none());
        // `fn four(t: T, s: String, v: T)` — final param is bare `T`, so the
        // leading `t: T` is a free argument, not a misplaced receiver: legal.
        let four = vec![
            Ty::Var(primary),
            Ty::nominal(ck_hir::TypeId(90), vec![]),
            Ty::Var(primary),
        ];
        assert!(check_receiver_position(&four, &idents(3), &[primary]).is_none());
        // `fn two()` / `fn plain(s: String)` — no bare `T` at all: a legal
        // non-method, never E0730.
        assert!(check_receiver_position(&[], &idents(0), &[primary]).is_none());
        assert!(
            check_receiver_position(
                &[Ty::nominal(ck_hir::TypeId(90), vec![])],
                &idents(1),
                &[primary]
            )
            .is_none()
        );
        // A trailing `Unknown` (how a non-primary type-param lifts) is *not* the
        // bare primary `T`, so a leading bare `T` with a non-`T` tail still fires.
        let tail_unknown = vec![Ty::Var(primary), Ty::Unknown];
        assert!(check_receiver_position(&tail_unknown, &idents(2), &[primary]).is_some());
    }
}
