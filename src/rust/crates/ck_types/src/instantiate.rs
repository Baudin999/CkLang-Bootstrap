//! Generic-call instantiation — TY3's core machinery.
//!
//! When the body walker reaches a call whose callee is a generic `fn`, it
//! produces a **fresh instantiation**: each canonical [`TypeVarId`] in the
//! signature is renamed to a freshly allocated `TypeVarId` (so two call sites
//! of `map` do not share `Var`s), then bindings are collected from two
//! sources, in this order
//! (`docs/impl/type-system/inference.md#generic-arguments`):
//!
//! 1. **Turbofish** — a `parse_all::<Int>(xs)` pins `T = Int` positionally,
//!    before anything else runs.
//! 2. **Arguments** — each argument is synthesized, then match-collected
//!    against the corresponding (post-substitution) parameter type.
//!
//! There is **no** expected-return source: the synthesis-only inference lock
//! (2026-05-28, `docs/impl/type-system/inference.md`) closes the door on
//! pulling a type inward from the surrounding context. The LHS annotation of
//! a `let`, the declared return of the enclosing fn — neither contributes to
//! a generic call's instantiation. If the arguments do not pin a type
//! parameter, the user writes a turbofish at the call site.
//!
//! Conflicts (the same `Var` pinned to two mutually-unassignable concretes by
//! distinct sources) fire **E0707**; a `Var` left unbound after every source
//! has run fires **E0706**. The two diagnostics are distinct from TY2's
//! E0702 because they carry binding-source provenance — the spec's locked
//! "distinct code" entry.
//!
//! The closure pass over `Var → Var` chains (the locked open item) walks the
//! binding map once; an unclosed chain is the same E0706.

use std::collections::HashMap;

use crate::{Ty, TypeVarId};

/// One in-flight call-site instantiation. Holds the renaming from each
/// canonical signature `Var` to its fresh per-call `Var`, the binding map
/// (each fresh `Var` → its concrete `Ty`, when pinned), and the source-span
/// provenance of each binding for the E0707 / E0706 diagnostic surface.
#[derive(Debug)]
pub struct Instantiation {
    /// Fresh `Var`s, in `FnSignature.type_params` order: `fresh[i]` is the
    /// instantiation rename of the i-th canonical type-param. Used by the
    /// turbofish source to pin positionally.
    pub fresh: Vec<TypeVarId>,
    /// One renaming map entry per signature `Var`. Read once to substitute
    /// the canonical signature into fresh-`Var` form; the substituted
    /// `params` and `ret` are what binding collection then reads.
    rename: HashMap<TypeVarId, TypeVarId>,
    /// Concrete pin for each fresh `Var`, when one source has bound it. A
    /// `None` entry means no source has pinned the slot yet; presence + a
    /// conflicting later source emits **E0707**. Stored alongside the source
    /// the binding came from, so a conflicting later source can be reported
    /// with both binding-source labels.
    bindings: HashMap<TypeVarId, (Ty, BindingOrigin)>,
}

/// Which source pinned a binding. Read by the E0707 diagnostic builder to
/// render the per-binding-source label set. Spans are filled in by the
/// builder from the walker's context: the i-th argument's expression span
/// for [`Self::Argument`]; the i-th turbofish type-argument's CST span for
/// [`Self::Turbofish`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingOrigin {
    /// The i-th type argument of the turbofish pinned this slot — index into
    /// the call's turbofish `<…>` list, positional. Turbofish runs first
    /// (`docs/impl/type-system/inference.md#generic-arguments`), so a later
    /// argument-source disagreement is reported with the turbofish as the
    /// first label.
    Turbofish(usize),
    /// The i-th argument's type pinned this slot — index into the call's
    /// `args` vector.
    Argument(usize),
}

impl Instantiation {
    /// Build a fresh instantiation for a signature whose canonical type
    /// parameters are `type_params`. The body walker passes `next_var` (a
    /// per-walker counter forked from [`SignatureTable::next_var`]) so the
    /// fresh `Var`s never alias a signature's.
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
    /// type before binding collection runs.
    #[must_use]
    pub fn substitute(&self, ty: &Ty) -> Ty {
        rewrite(ty, &|v| self.rename.get(&v).map(|fresh| Ty::Var(*fresh)))
    }

    /// Try to bind `var` to `ty` from `origin`. Returns the existing
    /// `(prior_ty, prior_origin)` if a conflicting binding already exists
    /// (the E0707 fire path); returns `None` if the bind was accepted (a new
    /// slot, or a redundant identical binding from a later source).
    pub fn try_bind(
        &mut self,
        var: TypeVarId,
        ty: Ty,
        origin: BindingOrigin,
    ) -> Option<(Ty, BindingOrigin)> {
        if let Some((prior_ty, prior_origin)) = self.bindings.get(&var) {
            if prior_ty == &ty {
                // Two sources happen to agree — fine, no conflict.
                None
            } else {
                Some((prior_ty.clone(), *prior_origin))
            }
        } else {
            self.bindings.insert(var, (ty, origin));
            None
        }
    }

    /// Collect bindings by structurally matching `arg` (concrete) against
    /// `param` (which may still contain fresh `Var`s). Each `Var` slot
    /// encountered on the `param` side binds to the matching slot on the
    /// `arg` side via [`Self::try_bind`]; any conflict is appended to
    /// `out_conflicts` instead of being raised, so the caller renders one
    /// E0707 per conflicting `Var` rather than aborting on the first.
    ///
    /// Non-`Var` mismatches (a `String` argument against an `Int` parameter
    /// when no `Var` is involved) are **not** TY3's concern — TY2's E0702
    /// fires after collection. Collection therefore tolerates structural
    /// mismatches and skips into the slots it understands.
    pub fn collect_from_match(
        &mut self,
        arg: &Ty,
        param: &Ty,
        origin: BindingOrigin,
        out_conflicts: &mut Vec<Conflict>,
    ) {
        match (param, arg) {
            // A `Var` slot on the parameter side pins to whatever the arg is.
            (Ty::Var(v), concrete) => {
                self.bind_var_or_conflict(*v, concrete, origin, out_conflicts);
            }
            // Recurse into nominals when the head matches: `List<A>` vs.
            // `List<Int>` binds `A = Int`. A head mismatch falls through to
            // TY2's E0702 (no Var to bind, no information for TY3).
            (
                Ty::Nominal {
                    id: pid,
                    args: pargs,
                },
                Ty::Nominal {
                    id: aid,
                    args: aargs,
                },
            ) if pid == aid && pargs.len() == aargs.len() => {
                for (p, a) in pargs.iter().zip(aargs.iter()) {
                    self.collect_from_match(a, p, origin, out_conflicts);
                }
            }
            // Function types: same shape, recurse on params and ret.
            (
                Ty::Fn {
                    params: pp,
                    ret: pr,
                },
                Ty::Fn {
                    params: ap,
                    ret: ar,
                },
            ) if pp.len() == ap.len() => {
                for (p, a) in pp.iter().zip(ap.iter()) {
                    self.collect_from_match(a, p, origin, out_conflicts);
                }
                self.collect_from_match(ar, pr, origin, out_conflicts);
            }
            // Union pairing — load-bearing for variant turbofish. See
            // [`Self::collect_union_pairs`] for the head-pairing rule.
            (Ty::Union(pmembers), Ty::Union(amembers)) => {
                self.collect_union_pairs(pmembers, amembers, origin, out_conflicts);
            }
            // A nominal argument against a union parameter: the payload-free
            // variant flow (`Maybe::None` against `Maybe::Some<?A> or
            // Maybe::None`). Treated as a 1-member union on the arg side so
            // the union-pairing code path handles both shapes.
            (Ty::Union(pmembers), arg @ Ty::Nominal { id: aid, .. }) => {
                self.collect_nominal_into_union(arg, *aid, pmembers, origin, out_conflicts);
            }
            // Everything else yields no binding information; TY2's E0702
            // catches outright mismatches at the boundary.
            _ => {}
        }
    }

    /// Bind `var` to `concrete` (cloned), or push the disagreement onto
    /// `out_conflicts` so the caller can render one **E0707** per conflict.
    fn bind_var_or_conflict(
        &mut self,
        var: TypeVarId,
        concrete: &Ty,
        origin: BindingOrigin,
        out_conflicts: &mut Vec<Conflict>,
    ) {
        if let Some((prior_ty, prior_origin)) = self.try_bind(var, concrete.clone(), origin) {
            out_conflicts.push(Conflict {
                var,
                a: prior_ty,
                a_origin: prior_origin,
                b: concrete.clone(),
                b_origin: origin,
            });
        }
    }

    /// Pair each parameter union member with each arg union member that
    /// shares its nominal head, then recurse to bind type arguments.
    ///
    /// The pairing is by-`TypeId`-and-arity, not positional: union member
    /// order is the canonical-sort order, not source order, so a positional
    /// pair would mis-bind. Members without a head counterpart on the other
    /// side are ignored — they contribute no binding, and the boundary
    /// case-2 check catches a genuine membership mismatch.
    fn collect_union_pairs(
        &mut self,
        pmembers: &[Ty],
        amembers: &[Ty],
        origin: BindingOrigin,
        out_conflicts: &mut Vec<Conflict>,
    ) {
        for pmember in pmembers {
            let Ty::Nominal { id: pid, .. } = pmember else {
                continue;
            };
            for amember in amembers {
                if let Ty::Nominal { id: aid, .. } = amember
                    && pid == aid
                {
                    self.collect_from_match(amember, pmember, origin, out_conflicts);
                }
            }
        }
    }

    /// Pair a nominal argument against each parameter union member sharing
    /// its head — the payload-free variant flow case.
    fn collect_nominal_into_union(
        &mut self,
        arg: &Ty,
        arg_id: ck_hir::TypeId,
        pmembers: &[Ty],
        origin: BindingOrigin,
        out_conflicts: &mut Vec<Conflict>,
    ) {
        for pmember in pmembers {
            if let Ty::Nominal { id: pid, .. } = pmember
                && *pid == arg_id
            {
                self.collect_from_match(arg, pmember, origin, out_conflicts);
            }
        }
    }

    /// Close any `Var → Var` chain in the binding map (the locked TY3 open
    /// item): if a binding points to another `Var` that itself has a binding,
    /// follow the chain to its concrete endpoint. Returns the list of `Var`s
    /// whose chain ended at another open `Var` — those are unpinned and fire
    /// **E0706**.
    pub fn close_var_chains(&mut self) {
        // Single-pass, bounded by the binding-map size — cheap. Read each
        // current binding, then write back the chain-closed concrete.
        let keys: Vec<TypeVarId> = self.bindings.keys().copied().collect();
        for k in keys {
            let (mut cur, origin) = self.bindings[&k].clone();
            // Follow Var → ... until we reach a non-Var or a Var with no
            // binding (the open endpoint).
            let mut seen: Vec<TypeVarId> = vec![k];
            while let Ty::Var(next) = cur {
                if seen.contains(&next) {
                    // Cycle (degenerate but possible if collection went
                    // weird). Stop; leave the partial binding as-is.
                    break;
                }
                seen.push(next);
                match self.bindings.get(&next) {
                    Some((t, _)) => cur = t.clone(),
                    None => break, // unpinned endpoint
                }
            }
            self.bindings.insert(k, (cur, origin));
        }
    }

    /// The position of `fresh` in this instantiation's [`Self::fresh`] list,
    /// if any. Used to map a fresh `Var` back to its declaration-order index
    /// in the callee's signature so diagnostics can render the source-text
    /// binder name (e.g. `T` rather than `?17`).
    #[must_use]
    pub fn canonical_index(&self, fresh: TypeVarId) -> Option<usize> {
        self.fresh.iter().position(|v| *v == fresh)
    }

    /// The closed binding of a fresh `Var` after [`Self::close_var_chains`],
    /// cloned. `None` is "no source pinned this slot" (the E0706 case). A
    /// `Some(Ty::Var(_))` endpoint is a binding that bottomed out at another
    /// still-open `Var` — typically the **caller's** own type parameter, the
    /// hypothesis-discharge case `TY4b` reads. A `Some(concrete)` is a fully
    /// pinned type. Distinct from [`Self::apply`], which *erases* a `Var`
    /// endpoint back to the original `Var`; the predicate check needs to see the
    /// endpoint to know whether to discharge or to look up.
    #[must_use]
    pub fn binding_of(&self, var: TypeVarId) -> Option<Ty> {
        self.bindings.get(&var).map(|(t, _)| t.clone())
    }

    /// The `Var`s that have no binding after every source + the closure pass.
    /// Each fires one **E0706** at the call site.
    pub fn unbound(&self) -> Vec<TypeVarId> {
        self.fresh
            .iter()
            .copied()
            .filter(|v| !matches!(self.bindings.get(v), Some((t, _)) if !matches!(t, Ty::Var(_))))
            .collect()
    }

    /// Apply the resolved bindings to `ty`. A `Var` with a concrete binding
    /// rewrites to that binding; a `Var` that is unbound or that points at
    /// another open `Var` after the closure pass stays a `Var` — the
    /// diagnostic for that case has already been raised, and keeping the
    /// `Var` in the side-table matches TY2's fail-soft invariant (downstream
    /// stages see a real, if incomplete, shape).
    #[must_use]
    pub fn apply(&self, ty: &Ty) -> Ty {
        rewrite(ty, &|v| match self.bindings.get(&v) {
            None | Some((Ty::Var(_), _)) => None,
            Some((concrete, _)) => Some(concrete.clone()),
        })
    }
}

/// A pair of conflicting bindings — the same `Var` pinned to two
/// mutually-incompatible concretes by two distinct sources. Rendered as one
/// **E0707** per conflict.
#[derive(Debug, Clone)]
pub struct Conflict {
    pub var: TypeVarId,
    pub a: Ty,
    pub a_origin: BindingOrigin,
    pub b: Ty,
    pub b_origin: BindingOrigin,
}

/// Substitute several `Ty::Var`s at once: each `(var, with)` in `subst` rewrites
/// `Ty::Var(var)` to `with`, leaving every other variable in place. The method-
/// call resolver (`TY5`) uses this to bind **all** of a trait's type-parameter
/// vars positionally to the chosen impl's type arguments, so a method naming the
/// trait's primary parameter (`fn duplicate(t: T) -> T`) *or* a non-primary one
/// (`fn into(t: T) -> U` under `impl Convert<Celsius, Fahrenheit>`) types
/// concretely rather than the fail-soft `Unknown`. The targets are concrete
/// impl-head types (no `Var`s), so a single pass suffices — there is no risk of
/// re-substituting an introduced variable.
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
        // Leaf types are unchanged. `Ty::Value` is a leaf too: its declared
        // type is a concrete scalar (no `Var` to substitute), and its literal
        // value never participates in type-variable instantiation.
        Ty::Primitive(_)
        | Ty::String
        | Ty::EmptyString
        | Ty::Nothing
        | Ty::Unit
        | Ty::Existential(_)
        | Ty::Unknown
        | Ty::Value { .. } => ty.clone(),
    }
}
