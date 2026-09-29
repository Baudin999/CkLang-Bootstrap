//! **A bound read off a parameter** (`docs/05-control.md`, "A type may name an
//! earlier parameter" and "A bound may be an argument").
//!
//! ```ck
//! fn read(path: String<64>, bytes: Size) -> List<byte, bytes>
//! fn dot(a: List<Int>, b: List<Int, a.size>) -> Int
//! ```
//!
//! Every bound in a signature comes from a parameter: from the parameter
//! itself when its type is the slot's (`bytes`), or from a value parameter of
//! its type (`a.size`). The lift writes either as [`ConstValue::Param`]. This
//! file owns what happens to that value afterwards:
//!
//! - [`settle_signature`] folds a projection whose parameter carries the number
//!   in its declared type (`a: List<Int, 4>`, then `a.size` is `4`);
//! - a **call** names the bound, so the checker reads each one off the call's
//!   arguments ([`Walker::synth_param_bound_call`]): a `Size` argument must be
//!   a value the compiler knows (`E0767`), and a projection reads the argument's
//!   type. The substituted parameters are checked as any others are, which is
//!   how `dot(a, b)` with two different bounds is `E0702`;
//! - a **stamp** replaces every [`ConstValue::Param`] in the body's checked
//!   types with the number its call supplied
//!   ([`crate::TypeckResults::param_stamped`]).
//!
//! Nothing is inferred from where the result goes: the only inputs are the
//! arguments.
//!
//! So a `fn` has no other source of a bound. A value binder in its `<…>` list,
//! `fn total<n: Size>(…)`, is refused where it is declared, E0768
//! ([`refuse_fn_value_binders`]): nothing at a call would supply its number.

use ck_diag::Diagnostic;
use ck_hir::{ExprId, ExprKind, Resolution, Symbol};
use ck_span::Span;
use ck_syntax::FnDecl;

use crate::check::Walker;
use crate::{BoundRead, ConstValue, ParamBound, Ty};

/// Refuse every value binder in `fn_decl`'s own `<…>` list (**E0768**). A type
/// binder stays; an `impl` head's binders are the head's, not the method's, and
/// are not read here.
pub(crate) fn refuse_fn_value_binders(
    fn_decl: FnDecl<'_>,
    src: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for binder in fn_decl.generic_params() {
        if binder.annotation().is_some() {
            let name = binder.name();
            diagnostics.push(crate::diag::e0768(name.text(src), name.span));
        }
    }
}

/// Every [`ParamBound`] `ty` mentions, pushed onto `out` in walk order.
pub(crate) fn collect_param_bounds(ty: &Ty, out: &mut Vec<ParamBound>) {
    match ty {
        Ty::Value {
            value: ConstValue::Param(p),
            ..
        } => out.push(*p),
        Ty::Nominal { args: members, .. } | Ty::Union(members) | Ty::Tuple(members) => {
            for m in members {
                collect_param_bounds(m, out);
            }
        }
        Ty::NamedTuple(components) => {
            for (_, c) in components {
                collect_param_bounds(c, out);
            }
        }
        Ty::Fn { params, ret } => {
            for p in params {
                collect_param_bounds(p, out);
            }
            collect_param_bounds(ret, out);
        }
        Ty::Value { .. }
        | Ty::Var(_)
        | Ty::Nothing
        | Ty::Unit
        | Ty::Existential(_)
        | Ty::Unknown => {}
    }
}

/// Whether `ty` mentions a [`ParamBound`] anywhere.
#[must_use]
pub fn names_a_param_bound(ty: &Ty) -> bool {
    let mut out = Vec::new();
    collect_param_bounds(ty, &mut out);
    !out.is_empty()
}

/// `ty` with each [`ConstValue::Param`] that `value_of` answers replaced by
/// that value. Composite types rebuild through their constructors, so the
/// absorbing-`Unknown` and union-normalization invariants hold.
pub fn map_param_bounds(ty: &Ty, value_of: &dyn Fn(&ParamBound) -> Option<ConstValue>) -> Ty {
    let map = |t: &Ty| map_param_bounds(t, value_of);
    match ty {
        Ty::Value {
            name,
            ty: declared,
            value: ConstValue::Param(p),
        } => match value_of(p) {
            Some(value) => Ty::Value {
                name: *name,
                ty: declared.clone(),
                value,
            },
            None => ty.clone(),
        },
        Ty::Nominal { id, args } => Ty::nominal(*id, args.iter().map(map).collect()),
        Ty::Union(members) => Ty::union(members.iter().map(map)),
        Ty::Tuple(components) => Ty::tuple(components.iter().map(map).collect()),
        Ty::NamedTuple(components) => {
            Ty::named_tuple(components.iter().map(|(n, c)| (*n, map(c))).collect())
        }
        Ty::Fn { params, ret } => Ty::func(params.iter().map(map).collect(), map(ret)),
        Ty::Value { .. }
        | Ty::Var(_)
        | Ty::Nothing
        | Ty::Unit
        | Ty::Existential(_)
        | Ty::Unknown => ty.clone(),
    }
}

/// The value a value parameter named `field` carries in `ty`, whatever its
/// form: `List<Int, 4>` answers `Int(4)`, `List<Int, bytes>` answers the
/// `bytes` bound. `None` when `ty` leaves it off.
pub(crate) fn slot_value(ty: &Ty, field: Symbol) -> Option<ConstValue> {
    let Ty::Nominal { args, .. } = ty else {
        return None;
    };
    args.iter().find_map(|a| match a {
        Ty::Value { name, value, .. } if *name == field => Some(value.clone()),
        _ => None,
    })
}

/// The value `bound` has when the parameters are typed `params` and each
/// `Size` parameter the signature names reads `sizes`: a projection reads its
/// parameter's type, a `Size` parameter reads its own entry. The ONE answer
/// every consumer uses, so a call site, a stamp and the size query agree.
pub fn bound_value(
    bound: &ParamBound,
    params: &[Ty],
    sizes: &dyn Fn(usize) -> Option<ConstValue>,
) -> Option<ConstValue> {
    match bound.field {
        Some(field) => params.get(bound.index).and_then(|t| slot_value(t, field)),
        None => sizes(bound.index),
    }
}

/// Fold each projection off a parameter whose declared type carries the
/// number: `fn f(a: List<Int, 4>, b: List<Int, a.size>)` types `b` as
/// `List<Int, 4>`. Parameters settle in order, so a chain (`c: List<Int,
/// b.size>`) reads the settled `b`. What stays symbolic is exactly what a
/// call supplies: a `Size` parameter, or the bound of a parameter that leaves
/// it off.
pub(crate) fn settle_signature(params: &mut [Ty], ret: &mut Ty) {
    for i in 0..params.len() {
        let settled = map_param_bounds(&params[i], &|b| bound_value(b, &params[..i], &|_| None));
        params[i] = settled;
    }
    *ret = map_param_bounds(ret, &|b| bound_value(b, params, &|_| None));
}

impl Walker<'_> {
    /// Type a call to a `fn` whose signature bounds a type by a parameter.
    /// Every bound is read off this call's arguments, the parameters are
    /// checked with the bounds substituted, and the substituted return type is
    /// the call's. Each argument is synthesized exactly once.
    ///
    /// A bound the call cannot supply leaves the positions naming it
    /// [`Ty::Unknown`]: its argument already drew `E0767`, and a second
    /// diagnostic about the same argument would state no new fact.
    pub(crate) fn synth_param_bound_call(
        &mut self,
        callee: ExprId,
        args: &[ExprId],
        sig: (&[Ty], &Ty),
        secondary: Span,
    ) -> Ty {
        let (arg_tys, params, ret) = self.supply_param_bounds(callee, args, sig, secondary);
        crate::method_call::check_arg_types(self, args, &arg_tys, &params, secondary);
        ret
    }

    /// Read every bound `sig` names off this call's arguments, record them for
    /// the stamp (`param_bound_args`), and answer the synthesized argument
    /// types beside the substituted parameters and return type. Checks no
    /// argument against its parameter: that is the caller's decision.
    pub(crate) fn supply_param_bounds(
        &mut self,
        callee: ExprId,
        args: &[ExprId],
        sig: (&[Ty], &Ty),
        secondary: Span,
    ) -> (Vec<Ty>, Vec<Ty>, Ty) {
        let arg_tys: Vec<Ty> = args
            .iter()
            .map(|&a| {
                let ty = self.synth(a);
                self.with_own_bound(a, ty)
            })
            .collect();
        let (params, ret) = self.settle_bound_call(callee, (args, &arg_tys), sig, secondary);
        (arg_tys, params, ret)
    }

    /// Type a method call whose selected impl method (`dispatch`) bounds a
    /// type by a parameter, exactly as [`Self::synth_param_bound_call`] types
    /// a `fn` call: the operands, data-last with the receiver, supply each
    /// bound, are checked against the method's parameters in this call, and
    /// the call's result is the method's return. The supplied values are
    /// recorded against the `MethodCall` (`call`), which keys its stamp.
    /// `None` when the method's signature reads no bound off a parameter,
    /// and the trait-level check the resolver ran stands.
    pub(crate) fn settle_method_bounds(
        &mut self,
        call: ExprId,
        dispatch: &crate::GenericInst,
        operands: (&[ExprId], &[Ty]),
        secondary: Span,
    ) -> Option<Ty> {
        let sig = self.signatures.fn_signature(dispatch.fn_id)?.clone();
        if !sig.params.iter().chain([&sig.ret]).any(names_a_param_bound) {
            return None;
        }
        let (params, ret) = {
            let ev = crate::StampEval::new(
                self.coherence,
                self.trait_methods,
                self.signatures,
                self.const_eval,
                self.interner,
            );
            let subst = crate::StampSubst::new(&sig.type_params, &dispatch.args);
            let params: Vec<Ty> = sig.params.iter().map(|p| subst.apply(p, &ev)).collect();
            (params, subst.apply(&sig.ret, &ev))
        };
        let (exprs, tys) = operands;
        let tys: Vec<Ty> = exprs
            .iter()
            .zip(tys)
            .map(|(&e, t)| self.with_own_bound(e, t.clone()))
            .collect();
        let (params, ret) = self.settle_bound_call(call, (exprs, &tys), (&params, &ret), secondary);
        crate::method_call::check_arg_types(self, exprs, &tys, &params, secondary);
        Some(ret)
    }

    /// The shared core of a bound-reading call: read each bound the
    /// signature names off the call's operands, record the supplied values
    /// under `key`, and answer the parameters and return type with the bounds
    /// substituted. Checks no operand: a `fn` or method call checks its
    /// operands, an effect operation's call does not (`crate::op_call`).
    fn settle_bound_call(
        &mut self,
        key: ExprId,
        (args, arg_tys): (&[ExprId], &[Ty]),
        (params, ret): (&[Ty], &Ty),
        secondary: Span,
    ) -> (Vec<Ty>, Ty) {
        let mut named = Vec::new();
        for p in params {
            collect_param_bounds(p, &mut named);
        }
        collect_param_bounds(ret, &mut named);
        named.sort();
        named.dedup();
        let mut supplied: Vec<(ParamBound, ConstValue)> = Vec::new();
        for bound in named {
            let value = match bound.field {
                Some(field) => arg_tys
                    .get(bound.index)
                    .and_then(|t| slot_value(t, field))
                    .or_else(|| self.arg_param_bound(*args.get(bound.index)?, Some(field))),
                None => args.get(bound.index).and_then(|&a| {
                    let v = self.known_bound(a);
                    if v.is_none() {
                        let span = self.body.expr(a).span;
                        let name = self.interner.resolve(bound.name).to_owned();
                        self.diagnostics
                            .push(crate::diag::e0767(&name, span, secondary));
                    }
                    v
                }),
            };
            if let Some(value) = value {
                supplied.push((bound, value));
            }
        }
        let value_of = |b: &ParamBound| {
            supplied
                .iter()
                .find(|(k, _)| k == b)
                .map(|(_, v)| v.clone())
        };
        // Asked BEFORE the substitution: afterwards a type may name the
        // CALLER's own bounds (`zeros(n)` inside a stamp keyed by `n`), which
        // is a value supplied, not one missing.
        let settle = |t: &Ty| {
            let mut mentioned = Vec::new();
            collect_param_bounds(t, &mut mentioned);
            if mentioned.iter().all(|b| value_of(b).is_some()) {
                map_param_bounds(t, &value_of)
            } else {
                Ty::Unknown
            }
        };
        let params: Vec<Ty> = params.iter().map(settle).collect();
        let ret = settle(ret);
        self.results.param_bound_args.insert(key, supplied);
        (params, ret)
    }

    /// `ty` as the enclosing template sees it: a bound-free parameter passed as
    /// itself carries its own bound (`xs: List<Int>` is `List<Int, xs.size>`
    /// inside every stamp), so a signature that reads that bound off it
    /// compares equal. Any other argument is its synthesized type.
    fn with_own_bound(&mut self, arg: ExprId, ty: Ty) -> Ty {
        let Ty::Nominal { id, args } = &ty else {
            return ty;
        };
        let slots = crate::bound_free_slots(&ty, self.interner);
        if slots.is_empty() {
            return ty;
        }
        let mut filled = args.clone();
        for (slot, field) in slots {
            let Some(ConstValue::Param(bound)) = self.arg_param_bound(arg, Some(field)) else {
                return ty;
            };
            let decl = self.interner.generic_params(*id).get(slot).copied();
            let (name, declared) =
                crate::lift::value_param_binding(decl.as_ref(), self.scope, self.interner);
            filled.push(Ty::Value {
                name,
                ty: Box::new(declared),
                value: ConstValue::Param(bound),
            });
        }
        Ty::nominal(*id, filled)
    }

    /// The value a `Size` argument supplies, if the compiler knows it here: a
    /// literal, a `const`, arithmetic over them, a `.size` read, or, inside a
    /// `fn` stamped per that very value, one of its own `Size` parameters its
    /// signature names in a type. A run-time value is `None` (Law 1: a
    /// capacity is never learned at run time).
    fn known_bound(&self, arg: ExprId) -> Option<ConstValue> {
        // `(8)::Size`: the coercion the argument's type already required
        // (nothing widens by itself, chapter 3) keeps the value it converts.
        if let ExprKind::Coerce { value } = self.body.expr(arg).kind {
            return self.known_bound(value);
        }
        if let Some(v) = self.known_int(arg) {
            return u64::try_from(v).ok().map(ConstValue::Int);
        }
        match self.results.bound_reads.get(&arg) {
            Some(BoundRead::Folded(v)) => return Some(ConstValue::Int(*v)),
            Some(BoundRead::Sig(bound)) => return Some(ConstValue::Param(*bound)),
            // A value binder of the enclosing impl (`c.size` on `c: String<n>`):
            // symbolic here, a number in each stamp, which is keyed by it.
            Some(BoundRead::Binder(binder)) => {
                return Some(ConstValue::Sym(crate::ConstExpr::Param(*binder)));
            }
            Some(BoundRead::Param { name, .. }) => {
                let ExprKind::FieldAccess { receiver, .. } = self.body.expr(arg).kind else {
                    return None;
                };
                return self.arg_param_bound(receiver, Some(*name));
            }
            None => {}
        }
        self.arg_param_bound(arg, None)
    }

    /// `arg` as a bound of the enclosing signature: a direct reference to its
    /// parameter `j`, read as itself (`field: None`, a `Size` parameter) or
    /// through its type's value parameter `field`. `Some` only when the
    /// enclosing signature names that very bound, which is what makes the fn
    /// a template stamped per value; or when `field` is read off a parameter
    /// whose type leaves it off, which makes it a template per argument type.
    fn arg_param_bound(&self, arg: ExprId, field: Option<Symbol>) -> Option<ConstValue> {
        let ExprKind::Ref(Resolution::Local(local)) = self.body.expr(arg).kind else {
            return None;
        };
        let index = self
            .results
            .param_locals
            .iter()
            .position(|l| *l == Some(local))?;
        let name = self
            .caller_generics
            .iter()
            .find(|b| b.param_index() == Some(index))?
            .name;
        let bound = ParamBound { index, name, field };
        let bound_free = field.is_some() && self.results.bound_free_params.contains_key(&local);
        (bound_free || self.named_bounds.contains(&bound)).then_some(ConstValue::Param(bound))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::{Interner, TypeData};
    use ck_span::{BytePos, FileId};

    fn list_of(list: ck_hir::TypeId, size: Symbol, value: ConstValue) -> Ty {
        Ty::nominal(
            list,
            vec![
                Ty::Unit,
                Ty::Value {
                    name: size,
                    ty: Box::new(Ty::Unit),
                    value,
                },
            ],
        )
    }

    fn world() -> (ck_hir::TypeId, Symbol, Symbol, Symbol) {
        let mut interner = Interner::new();
        let name = interner.intern("List");
        let list = interner.alloc_type(TypeData {
            name,
            span: Span::new(FileId(0), BytePos(0), BytePos(0)),
        });
        let (size, a, n) = (
            interner.intern("size"),
            interner.intern("a"),
            interner.intern("n"),
        );
        (list, size, a, n)
    }

    /// `fn f(a: List<_, 4>, b: List<_, a.size>) -> List<_, a.size>` types `b`
    /// and the result at `4`; a `Size` parameter stays the caller's.
    #[test]
    fn a_projection_off_a_sized_parameter_settles_in_the_signature() {
        let (list, size, a, n) = world();
        let a_size = ConstValue::Param(ParamBound {
            index: 0,
            name: a,
            field: Some(size),
        });
        let by_n = ConstValue::Param(ParamBound {
            index: 2,
            name: n,
            field: None,
        });
        let mut params = vec![
            list_of(list, size, ConstValue::Int(4)),
            list_of(list, size, a_size.clone()),
            Ty::Unit,
            list_of(list, size, by_n.clone()),
        ];
        let mut ret = list_of(list, size, a_size);
        settle_signature(&mut params, &mut ret);
        assert_eq!(params[1], list_of(list, size, ConstValue::Int(4)));
        assert_eq!(ret, list_of(list, size, ConstValue::Int(4)));
        assert_eq!(params[3], list_of(list, size, by_n));
        assert!(names_a_param_bound(&params[3]));
        assert!(!names_a_param_bound(&ret));
    }

    /// A projection off a parameter that leaves its bound off stays the
    /// caller's until a call or a stamp supplies it.
    #[test]
    fn a_projection_off_a_bound_free_parameter_waits_for_the_call() {
        let (list, size, a, _) = world();
        let bound = ParamBound {
            index: 0,
            name: a,
            field: Some(size),
        };
        let free = Ty::nominal(list, vec![Ty::Unit]);
        let mut params = vec![free, list_of(list, size, ConstValue::Param(bound))];
        let mut ret = Ty::Unit;
        settle_signature(&mut params, &mut ret);
        assert!(names_a_param_bound(&params[1]));
        let at_8 = [list_of(list, size, ConstValue::Int(8))];
        assert_eq!(
            bound_value(&bound, &at_8, &|_| None),
            Some(ConstValue::Int(8))
        );
    }
}
