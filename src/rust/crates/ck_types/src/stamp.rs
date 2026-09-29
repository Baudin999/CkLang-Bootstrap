//! A stamped copy's **type work**: the two rewrites a template's checked
//! results undergo before one monomorphized copy lowers. Split from
//! [`crate::check`] (R3) when the second joined the first.
//!
//! - [`TypeckResults::substituted`] (LC6): a generic `fn`'s `Var`s, pinned by
//!   the turbofish.
//! - [`TypeckResults::bound_stamped`] (`docs/05-control.md` ruling 3): a
//!   bound-free parameter's type, supplied by the caller's argument.
//! - [`TypeckResults::param_stamped`] (`docs/05-control.md`, "A bound may be
//!   an argument"): each bound a signature reads off a parameter, supplied by
//!   the call.
//!
//! Neither re-infers anything. The body is checked once against its template
//! and each copy is a deterministic rewrite of those results.

use ck_hir::{Body, ExprKind, LocalId, Resolution};

use crate::bound_free::value_arg;
use crate::check::{GenericInst, ImplInst, TypeckResults};
use crate::param_bound::map_param_bounds;
use crate::{BoundRead, ConstValue, ParamBound, Ty};

impl TypeckResults {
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
            // The impl instantiations substitute exactly as the generic ones
            // do — a symbolic head arg is the caller's own `Var`, and a stamp
            // pins it. Re-collected rather than mapped in place: substitution
            // can make two rows equal (`Box<T>` and `Box<Int>` under `T =
            // Int`), and a set holding both would be claiming two
            // instantiations where the program has one.
            impl_insts: self
                .impl_insts
                .iter()
                .map(|inst| ImplInst {
                    trait_id: inst.trait_id,
                    args: inst.args.iter().map(&sub).collect(),
                })
                .collect(),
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
            // A `Var` never names a bound, so neither table moves here.
            bound_reads: self.bound_reads.clone(),
            param_locals: self.param_locals.clone(),
            bound_free_params: self.bound_free_params.clone(),
            param_bound_args: self.param_bound_args.clone(),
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
        self.impl_insts = self
            .impl_insts
            .iter()
            .map(|inst| ImplInst {
                trait_id: inst.trait_id,
                args: inst.args.iter().map(map).collect(),
            })
            .collect();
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
