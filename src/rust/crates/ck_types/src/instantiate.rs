//! Generic-call instantiation — TY3's core machinery.
//!
//! When the body walker reaches a call whose callee is a generic `fn`, it
//! produces a **fresh instantiation**: each canonical [`TypeVarId`] in the
//! signature is renamed to a freshly allocated `TypeVarId` (so two call sites
//! of `map` do not share `Var`s), then bindings come from two sources, in
//! order:
//!
//! 1. **Turbofish** — `parse_all::<Int>(xs)` pins `T = Int` positionally.
//!    Inside a generic body the turbofish may name the caller's own binder
//!    (`inner::<T>(x)`), which lifts to that binder's canonical `Var` — the
//!    symbolic pin the `TY4b` hypothesis-discharge reads.
//! 2. **Arguments** (R11, `redesign_lists.md`; owner, 2026-09-29, reversing
//!    plan.md §5) — each parameter type is matched against its argument's
//!    type, one direction ([`pins_from_arguments`]): `id(42)` pins `T = Int`.
//!    A slot the turbofish pinned stays pinned; an open slot several arguments
//!    reach takes the type the others flow into, and an argument that
//!    disagrees is the ordinary E0702 against the pinned parameter.
//!
//! There is **no** expected-return source (the 2026-05-28 synthesis-only
//! lock): the LHS annotation of a `let`, the declared return of the enclosing
//! fn — neither contributes. So the turbofish is what remains for a parameter
//! only the result names (`zero::<Int>()`); one nothing pins is **E0706**, and
//! the call's result is [`Ty::Unknown`] so no second diagnostic follows.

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

    /// Pin each still-open slot from the call's arguments, one direction
    /// ([`pins_from_arguments`]): `params` are the instantiated parameter types,
    /// `arg_tys` the synthesized argument types, position for position.
    pub fn pin_from_arguments(&mut self, params: &[Ty], arg_tys: &[Ty]) {
        let open = |v: TypeVarId| self.fresh.contains(&v) && !self.bindings.contains_key(&v);
        for (var, ty) in pins_from_arguments(params, arg_tys, &open) {
            self.bind(var, ty);
        }
    }

    /// Apply the bindings as [`Self::apply`] does, with every slot nothing
    /// pinned read as [`Ty::Unknown`]: the call's result type once its
    /// E0706 has fired, so a slot's one cause draws one diagnostic.
    #[must_use]
    pub fn close(&self, ty: &Ty) -> Ty {
        rewrite(ty, &|v| {
            self.bindings
                .get(&v)
                .cloned()
                .or_else(|| self.fresh.contains(&v).then_some(Ty::Unknown))
        })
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

/// Pin the `open` variables of `params` from the call's `args`, one direction
/// (R11): each parameter's shape is matched against its argument's, and an
/// open `Var` where the argument has a type is a candidate for that type
/// ([`candidates_from_argument`]). Nothing flows back into an argument, and
/// nothing comes from where the result goes.
///
/// A variable with several candidates takes the one every other flows into
/// (`assignable`): `reduce(Option::None, (acc: Option<Int>, v: Int) => …)`
/// offers the bare variant `Option::None` and the union `Option<Int>`, and
/// the union is the type both arguments are. Candidates no one of which holds
/// the rest take the first, and the arguments that disagree with it are the
/// ordinary E0702.
pub(crate) fn pins_from_arguments(
    params: &[Ty],
    args: &[Ty],
    open: &dyn Fn(TypeVarId) -> bool,
) -> Vec<(TypeVarId, Ty)> {
    let mut candidates = Vec::new();
    for (param, arg) in params.iter().zip(args) {
        candidates_from_argument(param, arg, open, &mut candidates);
    }
    let mut pins: Vec<(TypeVarId, Ty)> = Vec::new();
    for (var, _) in &candidates {
        if pins.iter().any(|(p, _)| p == var) {
            continue;
        }
        let of_var: Vec<&Ty> = candidates
            .iter()
            .filter(|(v, _)| v == var)
            .map(|(_, t)| t)
            .collect();
        let widest = of_var
            .iter()
            .find(|c| of_var.iter().all(|o| crate::assignable(o, c)))
            .unwrap_or(&of_var[0]);
        pins.push((*var, (*widest).clone()));
    }
    pins
}

/// Every candidate binding one argument offers: the parameter's shape is
/// matched against the argument's type. An argument that is [`Ty::Unknown`]
/// (an error already reported) or [`Ty::Nothing`] (it never arrives) offers
/// nothing. A union parameter is not matched: which member an argument fills
/// is not a question one direction can answer.
fn candidates_from_argument(
    param: &Ty,
    arg: &Ty,
    open: &dyn Fn(TypeVarId) -> bool,
    out: &mut Vec<(TypeVarId, Ty)>,
) {
    let each = |ps: &[Ty], args: &[Ty], out: &mut Vec<(TypeVarId, Ty)>| {
        if ps.len() == args.len() {
            for (p, a) in ps.iter().zip(args) {
                candidates_from_argument(p, a, open, out);
            }
        }
    };
    match (param, arg) {
        (_, Ty::Unknown | Ty::Nothing) => {}
        (Ty::Var(v), _) => {
            if open(*v) {
                out.push((*v, arg.clone()));
            }
        }
        (Ty::Nominal { id: p, args: pa }, Ty::Nominal { id: a, args: aa }) if p == a => {
            each(pa, aa, out);
        }
        (Ty::Tuple(pa), Ty::Tuple(aa)) => each(pa, aa, out),
        (
            Ty::Fn {
                params: pp,
                ret: pr,
            },
            Ty::Fn {
                params: ap,
                ret: ar,
            },
        ) => {
            each(pp, ap, out);
            candidates_from_argument(pr, ar, open, out);
        }
        _ => {}
    }
}

/// Substitute several `Ty::Var`s at once: each `(var, with)` in `subst` rewrites
/// `Ty::Var(var)` to `with`, leaving every other variable in place. It is the
/// one substitution every binder map goes through: a trait's parameters to the
/// selected impl's arguments at a method call (`impl Convert<Celsius,
/// Fahrenheit>` types `fn into(t: T) -> U` concretely), a generic call's pins,
/// and an impl method checked against its trait's signature.
///
/// One pass, never a fixpoint: a target may itself hold variables (the
/// caller's own binder, which the caller's stamp substitutes later), and they
/// are left as they are, never rewritten again by this map.
pub(crate) fn subst_vars(ty: &Ty, subst: &[(TypeVarId, Ty)]) -> Ty {
    rewrite(ty, &|v| {
        subst
            .iter()
            .find_map(|(var, with)| (*var == v).then(|| with.clone()))
    })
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
        Ty::Nothing | Ty::Unit | Ty::Existential(_) | Ty::Unknown | Ty::Value { .. } => ty.clone(),
    }
}
