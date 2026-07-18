//! Generic-call instantiation — TY3's core machinery, narrowed to the
//! manifest-only rule (plan.md §5, LC6).
//!
//! When the body walker reaches a call whose callee is a generic `fn`, it
//! produces a **fresh instantiation**: each canonical [`TypeVarId`] in the
//! signature is renamed to a freshly allocated `TypeVarId` (so two call sites
//! of `map` do not share `Var`s), then bindings come from exactly ONE source:
//!
//! 1. **Turbofish** — `parse_all::<Int>(xs)` pins `T = Int` positionally.
//!    Inside a generic body the turbofish may name the caller's own binder
//!    (`inner::<T>(x)`), which lifts to that binder's canonical `Var` — the
//!    symbolic pin the `TY4b` hypothesis-discharge reads.
//!
//! **Arguments never pin** (the owner's 2026-07-02 lock, plan.md §5; the
//! landed precedent is [`crate::variant_ctor`]'s E0706): argument types are
//! synthesized and *checked* against the substituted parameters, but they are
//! never a binding source — no structural match, no backwards inference. There
//! is likewise **no** expected-return source (the 2026-05-28 synthesis-only
//! lock): the LHS annotation of a `let`, the declared return of the enclosing
//! fn — neither contributes. If the turbofish does not pin a type parameter,
//! the call is a hard **E0706** per parameter.
//!
//! With one positional source, conflicting bindings cannot arise — the E0707
//! diagnostic and the argument-side collection machinery retired with the
//! lock (LC6).

use std::collections::HashMap;

use ck_hir::Symbol;

use crate::{Ty, TypeVarId};

/// One in-flight call-site instantiation. Holds the renaming from each
/// canonical signature `Var` to its fresh per-call `Var` and the binding map
/// (each fresh `Var` → its pinned `Ty`, when the turbofish pinned it).
#[derive(Debug)]
pub struct Instantiation {
    /// Fresh `Var`s, in `FnSignature.type_params` order: `fresh[i]` is the
    /// instantiation rename of the i-th canonical type-param. Used by the
    /// turbofish source to pin positionally.
    pub fresh: Vec<TypeVarId>,
    /// One renaming map entry per signature `Var`. Read once to substitute
    /// the canonical signature into fresh-`Var` form; the substituted
    /// `params` and `ret` are what the argument checks then read.
    rename: HashMap<TypeVarId, TypeVarId>,
    /// The turbofish pin for each fresh `Var`. An absent entry means the
    /// slot is unpinned — **E0706** (unless it is the symbolic
    /// caller-binder case the unbound reporter exempts).
    bindings: HashMap<TypeVarId, Ty>,
}

impl Instantiation {
    /// Build a fresh instantiation for a signature whose canonical type
    /// parameters are `type_params`. The body walker passes `next_var` (a
    /// per-walker counter forked from [`SignatureTable::next_var`]) so the
    /// fresh `Var`s never alias a signature's.
    ///
    /// [`SignatureTable::next_var`]: crate::signature::SignatureTable::next_var
    pub fn new(type_params: &[TypeVarId], next_var: &mut u32) -> Self {
        let mut fresh = Vec::with_capacity(type_params.len());
        let mut rename = HashMap::with_capacity(type_params.len());
        for &canon in type_params {
            let v = TypeVarId(*next_var);
            *next_var = next_var
                .checked_add(1)
                .expect("ck_types: TypeVarId space exhausted (> u32::MAX)");
            fresh.push(v);
            rename.insert(canon, v);
        }
        Self {
            fresh,
            rename,
            bindings: HashMap::new(),
        }
    }

    /// Substitute canonical signature `Var`s with this instantiation's fresh
    /// ones throughout `ty`. Used to rewrite each parameter and the return
    /// type before the turbofish pins run.
    #[must_use]
    pub fn substitute(&self, ty: &Ty) -> Ty {
        rewrite(ty, &|v| self.rename.get(&v).map(|fresh| Ty::Var(*fresh)))
    }

    /// Pin `var` to `ty` — the turbofish source. Positional and single-source,
    /// so each fresh `Var` is bound at most once (the debug assert guards the
    /// invariant the E0707 machinery used to police).
    pub fn bind(&mut self, var: TypeVarId, ty: Ty) {
        let prior = self.bindings.insert(var, ty);
        debug_assert!(
            prior.is_none(),
            "a turbofish slot pinned the same type variable twice"
        );
    }

    /// The position of `fresh` in this instantiation's [`Self::fresh`] list,
    /// if any. Used to map a fresh `Var` back to its declaration-order index
    /// in the callee's signature so diagnostics can render the source-text
    /// binder name (e.g. `T` rather than `?17`).
    #[must_use]
    pub fn canonical_index(&self, fresh: TypeVarId) -> Option<usize> {
        self.fresh.iter().position(|v| *v == fresh)
    }

    /// The binding of a fresh `Var`, cloned. `None` is "the turbofish did not
    /// pin this slot" (the E0706 case). A `Some(Ty::Var(_))` endpoint is a
    /// **symbolic** pin — the turbofish named the **caller's** own type
    /// parameter (`inner::<T>(x)`), the hypothesis-discharge case `TY4b`
    /// reads. A `Some(concrete)` is a fully pinned type. Distinct from
    /// [`Self::apply`], which *erases* a `Var` endpoint back to the original
    /// `Var`; the predicate check needs to see the endpoint to know whether
    /// to discharge or to look up.
    #[must_use]
    pub fn binding_of(&self, var: TypeVarId) -> Option<Ty> {
        self.bindings.get(&var).cloned()
    }

    /// The `Var`s with no **concrete** binding: unpinned slots and symbolic
    /// caller-binder pins alike. Each fires one **E0706** at the call site
    /// unless the unbound reporter's caller-binder exemption applies.
    pub fn unbound(&self) -> Vec<TypeVarId> {
        self.fresh
            .iter()
            .copied()
            .filter(|v| !matches!(self.bindings.get(v), Some(t) if !matches!(t, Ty::Var(_))))
            .collect()
    }

    /// Apply the resolved bindings to `ty`. Every pinned `Var` rewrites to its
    /// binding **verbatim**, uniformly over concrete and symbolic type
    /// arguments: a `Var` pinned to a concrete becomes that concrete; a `Var`
    /// pinned to another `Var` (a symbolic caller-binder pin — a callee's `T`
    /// threaded through a caller's `::<T>` turbofish) becomes that caller
    /// `Var`, so the pin propagates into the synthesized return type instead of
    /// being dropped (the F5b hypothesis-discharge case: `wrap<T>` returning
    /// `identity::<T>(v)` must type its tail at the caller's `T`, not a stray
    /// fresh var, or a spurious E0722 fires). An **unpinned** `Var` (no entry
    /// at all) stays a `Var` — its E0706 has already been raised, and keeping
    /// the `Var` matches TY2's fail-soft invariant (downstream stages see a
    /// real, if incomplete, shape). [`Self::close_var_chains`] has already
    /// collapsed each binding to its endpoint, so this single rewrite never
    /// re-chases a `Var → Var → concrete` chain.
    #[must_use]
    pub fn apply(&self, ty: &Ty) -> Ty {
        rewrite(ty, &|v| self.bindings.get(&v).cloned())
    }
}

/// Substitute several `Ty::Var`s at once: each `(var, with)` in `subst` rewrites
/// `Ty::Var(var)` to `with`, leaving every other variable in place. The method-
/// call resolver (`TY5`) uses this to bind **all** of a trait's type-parameter
/// vars positionally to the chosen impl's type arguments, so a method naming the
/// trait's primary parameter (`fn duplicate(t: T) -> T`) *or* a non-primary one
/// (`fn into(t: T) -> U` under `impl Convert<Celsius, Fahrenheit>`) types
/// concretely rather than the fail-soft `Unknown`. The targets are concrete
/// impl-head types (no `Var`s), so a single pass suffices — there is no risk of
/// re-substituting an introduced variable. The LC6 monomorphizer reaches the
/// same rewrite through [`substitute_ty`].
pub(crate) fn subst_vars(ty: &Ty, subst: &[(TypeVarId, Ty)]) -> Ty {
    rewrite(ty, &|v| {
        subst
            .iter()
            .find_map(|(var, with)| (*var == v).then(|| with.clone()))
    })
}

/// Substitute type variables throughout `ty`: each `(var, with)` pair in
/// `subst` rewrites `Ty::Var(var)` to `with`, leaving every other variable in
/// place. The public seam of the LC6 monomorphizer: the driver substitutes a
/// generic signature's canonical `Var`s with a stamp's concrete type
/// arguments (deterministic template stamping — plan.md §5, never inference).
#[must_use]
pub fn substitute_ty(ty: &Ty, subst: &[(TypeVarId, Ty)]) -> Ty {
    subst_vars(ty, subst)
}

/// Rewrite `ty` by mapping each `Ty::Var(v)` through `f`. `None` leaves the
/// `Var` in place; `Some(t)` replaces it. Composite types are rebuilt through
/// `Ty::nominal` / `Ty::func` / `Ty::union` so the absorbing-`Unknown` and
/// normalization invariants hold after the rewrite.
fn rewrite<F>(ty: &Ty, f: &F) -> Ty
where
    F: Fn(TypeVarId) -> Option<Ty>,
{
    match ty {
        Ty::Var(v) => f(*v).unwrap_or(Ty::Var(*v)),
        Ty::Nominal { id, args } => {
            let new_args: Vec<Ty> = args.iter().map(|a| rewrite(a, f)).collect();
            Ty::nominal(*id, new_args)
        }
        Ty::Fn { params, ret } => {
            let new_params: Vec<Ty> = params.iter().map(|p| rewrite(p, f)).collect();
            Ty::func(new_params, rewrite(ret, f))
        }
        Ty::Union(members) => {
            let new_members: Vec<Ty> = members.iter().map(|m| rewrite(m, f)).collect();
            Ty::union(new_members)
        }
        Ty::Tuple(components) => {
            let new_components: Vec<Ty> = components.iter().map(|c| rewrite(c, f)).collect();
            Ty::tuple(new_components)
        }
        Ty::NamedTuple(components) => {
            let new_components: Vec<(Symbol, Ty)> = components
                .iter()
                .map(|(name, c)| (*name, rewrite(c, f)))
                .collect();
            Ty::named_tuple(new_components)
        }
        // Leaf types are unchanged. `Ty::Value` is a leaf too: its declared
        // type is a concrete scalar (no `Var` to substitute), and its literal
        // value never participates in type-variable instantiation. An actor
        // reference is a leaf as well: actors take no type arguments (MA2c).
        // (`String<N>` / `EmptyString` are now `Ty::Nominal` — the arm above
        // rewrites their args, a no-op over the `Value` bound.)
        Ty::Nothing
        | Ty::Unit
        | Ty::Existential(_)
        | Ty::Actor(_)
        | Ty::Unknown
        | Ty::Value { .. } => ty.clone(),
    }
}
