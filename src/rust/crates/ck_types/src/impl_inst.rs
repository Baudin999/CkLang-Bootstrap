//! A call's **instantiation of an impl head**: the value each of the impl's
//! binders takes at one call, and the dispatch that names the impl method at
//! those values.
//!
//! ```ck
//! impl<T> Holder<Box<T>, T> { fn first(c: Box<T>) -> T = c.item }
//! impl Counter<List<Int, n>> { fn count(c: List<Int, n>) -> usize = … }
//! ```
//!
//! `Holder::first(b)` with `b: Box<Int>` binds `T = Int`, and `Counter::count(xs)`
//! with `xs: List<Int, 8>` binds `n = 8`. Each binder is read off the operand
//! that fills the head position naming it, by structure: the head's own
//! variables are matched against the operand, never compared by number. The
//! resulting [`GenericInst`] names the impl method and one argument per binder
//! of its signature, impl binders first; the driver stamps the method from it
//! exactly as it stamps a generic `fn` from a turbofish (LC6).
//!
//! A binder no operand reaches (a bare `c: List` receiver names no `n`) stays
//! [`Ty::Unknown`]. That is a fact about the call, not a guess: a method whose
//! checked types never mention the binder needs no value for it, and one that
//! does is refused by the stamp rather than lowered with a missing number.

use ck_hir::{ImplId, Interner, Symbol};

use crate::check::GenericInst;
use crate::lift::{GenericParam, GenericParamKind};
use crate::signature::SignatureTable;
use crate::trait_methods::TraitMethodSig;
use crate::{ConstExpr, ConstValue, Ty, TypeVarId};

/// What one call binds an impl head's binders to: the ONE capture walk, read
/// for dispatch ([`Self::args`]), for the result type ([`Self::types`],
/// [`Self::env`]) and for the conflict E0749 reports ([`Self::conflict`]).
#[derive(Default)]
pub(crate) struct HeadBinds {
    /// Each head type variable (`T` in `Box<T>`), to the operand type under it.
    types: Vec<(TypeVarId, Ty)>,
    /// Each head value binder (`n` in `List<Int, n>`), to the operand's value
    /// in that slot: a number, or a caller's own binder still to be stamped.
    values: Vec<(Symbol, Ty)>,
    /// The first binder two operands made different things.
    conflict: Option<Conflict>,
}

/// One binder bound twice, differently: `impl Equals<String<n>>` at a
/// `String<4>` and a `String<2>`, or `impl<T> Pair<Box<T>, Box<T>>` at a
/// `Box<Int>` and a `Box<Bool>`. No single value satisfies the head.
pub(crate) struct Conflict {
    binder: Binder,
    /// What the first operand bound it to.
    pub(crate) first: Ty,
    /// What a later operand bound it to.
    pub(crate) second: Ty,
}

/// Which binder a [`Conflict`] is about.
enum Binder {
    Type(TypeVarId),
    Value(Symbol),
}

impl Conflict {
    /// The binder's source name, read off the impl's `binders`.
    pub(crate) fn name(&self, binders: &[GenericParam], interner: &Interner) -> String {
        let sym = match self.binder {
            Binder::Value(sym) => Some(sym),
            Binder::Type(var) => binders
                .iter()
                .find(|b| b.var() == Some(var))
                .map(|b| b.name),
        };
        sym.map_or_else(|| "?".to_owned(), |s| interner.resolve(s).to_owned())
    }
}

impl HeadBinds {
    /// Bind the head `head_args` against the call's data-last `operands`: each
    /// trait type variable that fills a method parameter slot pairs that
    /// slot's operand with the head argument in the same trait position. The
    /// same walk records value binders, so sizes are read here too, and
    /// [`Self::env`] hands them to `method_call::capture_and_subst`'s
    /// const-eval.
    pub(crate) fn capture(sig: &TraitMethodSig, operands: &[Ty], head_args: &[Ty]) -> Self {
        let mut binds = Self::default();
        for (i, &var) in sig.type_param_vars.iter().enumerate() {
            let Some(head) = head_args.get(i) else {
                continue;
            };
            for (slot, param) in sig.params.iter().enumerate() {
                if matches!(param, Ty::Var(v) if *v == var)
                    && let Some(operand) = operands.get(slot)
                {
                    binds.bind(head, operand);
                }
            }
        }
        binds
    }

    /// Bind a head's first argument against the type a turbofish pinned in its
    /// place (`crate::pinned_call`): the pin is the operand there.
    pub(crate) fn pinned(head: &Ty, pinned: &Ty) -> Self {
        let mut binds = Self::default();
        binds.bind(head, pinned);
        binds
    }

    /// Match one head type against the operand type in its position. The
    /// first binding of a binder stands; a later, different one is the
    /// [`Conflict`].
    fn bind(&mut self, head: &Ty, operand: &Ty) {
        match (head, operand) {
            (Ty::Var(v), _) => match self.types.iter().find(|(b, _)| b == v) {
                Some((_, prev)) => {
                    let prev = prev.clone();
                    self.note_conflict(Binder::Type(*v), prev, operand);
                }
                None => self.types.push((*v, operand.clone())),
            },
            (
                Ty::Value {
                    value: ConstValue::Sym(ConstExpr::Param(name)),
                    ..
                },
                Ty::Value { value, .. },
            ) => match self.values.iter().find(|(b, _)| b == name) {
                Some((_, prev @ Ty::Value { value: first, .. })) if first != value => {
                    let prev = prev.clone();
                    self.note_conflict(Binder::Value(*name), prev, operand);
                }
                Some(_) => {}
                None => self.values.push((*name, operand.clone())),
            },
            (Ty::Nominal { id: h, args: ha }, Ty::Nominal { id: o, args: oa }) if h == o => {
                for (h, o) in ha.iter().zip(oa) {
                    self.bind(h, o);
                }
            }
            (Ty::Tuple(ha), Ty::Tuple(oa)) => {
                for (h, o) in ha.iter().zip(oa) {
                    self.bind(h, o);
                }
            }
            _ => {}
        }
    }

    fn note_conflict(&mut self, binder: Binder, first: Ty, second: &Ty) {
        if self.conflict.is_none() && first != *second {
            self.conflict = Some(Conflict {
                binder,
                first,
                second: second.clone(),
            });
        }
    }

    /// The head type variables' bindings, for substituting an output head
    /// argument (`T` in `Holder<Box<T>, T>`'s second position).
    pub(crate) fn types(&self) -> &[(TypeVarId, Ty)] {
        &self.types
    }

    /// The value binders bound to numbers (`sa → 4`, `sb → 2`): the env the
    /// const-eval folds an output head's size arithmetic over.
    pub(crate) fn env(&self) -> Vec<(Symbol, u64)> {
        self.values
            .iter()
            .filter_map(|(name, ty)| match ty {
                Ty::Value {
                    value: ConstValue::Int(v),
                    ..
                } => Some((*name, *v)),
                _ => None,
            })
            .collect()
    }

    /// The first binder the operands made two different things, if any.
    pub(crate) fn conflict(&self) -> Option<&Conflict> {
        self.conflict.as_ref()
    }

    /// One argument per impl binder, in `binders` order: what this call bound
    /// it to, or [`Ty::Unknown`] when no operand reached it.
    pub(crate) fn args(&self, binders: &[GenericParam]) -> Vec<Ty> {
        binders
            .iter()
            .map(|b| {
                let bound = match b.kind {
                    GenericParamKind::Type { var } => {
                        self.types.iter().find(|(v, _)| *v == var).map(|(_, t)| t)
                    }
                    GenericParamKind::Value { .. } => self
                        .values
                        .iter()
                        .find(|(n, _)| *n == b.name)
                        .map(|(_, t)| t),
                    GenericParamKind::Param { .. } => None,
                };
                bound.cloned().unwrap_or(Ty::Unknown)
            })
            .collect()
    }
}

/// Which of a template's `binders` its checked results mention: in its
/// signature (`params`, `ret`), a recorded type, a local, or an argument it
/// passes on to another dispatch. A method whose body never mentions an impl
/// binder is one copy for every value of it (`len` over `List<Int, n>` reads no
/// `n`); one that does is stamped per value, like a generic `fn`.
#[must_use]
pub fn binders_in_use(
    binders: &[GenericParam],
    (params, ret): (&[Ty], &Ty),
    results: &crate::TypeckResults,
) -> Vec<bool> {
    let mut tys = params
        .iter()
        .chain(std::iter::once(ret))
        .chain(results.types.values())
        .chain(results.locals.values())
        .chain(results.generic_insts.values().flat_map(|g| g.args.iter()));
    let mut used = vec![false; binders.len()];
    tys.try_for_each(|ty| {
        for (flag, binder) in used.iter_mut().zip(binders) {
            *flag = *flag || mentions(ty, binder);
        }
        if used.iter().all(|u| *u) {
            None
        } else {
            Some(())
        }
    });
    used
}

/// Refuse what an impl's binders cannot mean, each at the impl rather than as
/// a silently missing row: a value binder in its `<…>` list (**E0768**, a size
/// binds by appearing in the head), a type binder its head never names
/// (**E0770**, nothing could bind it), and a bare binder filling one of the
/// trait's input positions (**E0769**, it keys no type). `true` when the impl
/// registers no row, which is the E0769 case only: the other two leave a head
/// that keys and dispatches, so the call is not refused a second time.
pub(crate) fn refuse_impl_binders(
    impl_decl: ck_syntax::ImplDecl<'_>,
    (binders, type_args, input_positions): (&[GenericParam], &[Ty], &[usize]),
    (src, trait_name): (&str, &str),
    diagnostics: &mut Vec<ck_diag::Diagnostic>,
) -> bool {
    let mut refused = false;
    for binder in ck_syntax::generic_params(impl_decl.node()) {
        let name = binder.name();
        if binder.annotation().is_some() {
            diagnostics.push(crate::diag::e0768_impl(name.text(src), name.span));
        }
    }
    for binder in binders.iter().filter(|b| b.var().is_some()) {
        if !type_args.iter().any(|arg| mentions(arg, binder)) {
            diagnostics.push(crate::diag::e0770(name_of(binder, src), binder.decl_span));
        }
    }
    let arg_spans: Vec<_> = impl_decl.type_args().map(|t| t.node().span).collect();
    let trait_ref = impl_decl
        .trait_name()
        .map_or(impl_decl.node().span, |t| t.span);
    for &i in input_positions {
        let (Some(Ty::Var(v)), Some(&span)) = (type_args.get(i), arg_spans.get(i)) else {
            continue;
        };
        if let Some(binder) = binders.iter().find(|b| b.var() == Some(*v)) {
            let name = name_of(binder, src);
            diagnostics.push(crate::diag::e0769(name, trait_name, span, trait_ref));
            refused = true;
        }
    }
    refused
}

/// A binder's source spelling, read at its declaration.
fn name_of<'s>(binder: &GenericParam, src: &'s str) -> &'s str {
    src.get(binder.decl_span.start.to_usize()..binder.decl_span.end.to_usize())
        .unwrap_or("?")
}

/// Whether `ty` names `binder`: its variable, or a symbolic value over it.
fn mentions(ty: &Ty, binder: &GenericParam) -> bool {
    let any = |ts: &[Ty]| ts.iter().any(|t| mentions(t, binder));
    match ty {
        Ty::Var(v) => binder.var() == Some(*v),
        Ty::Value {
            value: ConstValue::Sym(expr),
            ..
        } => binder.is_value() && expr_mentions(expr, binder.name),
        Ty::Value { ty, .. } => mentions(ty, binder),
        Ty::Nominal { args, .. } => any(args),
        Ty::Union(members) | Ty::Tuple(members) => any(members),
        Ty::NamedTuple(components) => components.iter().any(|(_, c)| mentions(c, binder)),
        Ty::Fn { params, ret } => any(params) || mentions(ret, binder),
        Ty::Nothing | Ty::Unit | Ty::Existential(_) | Ty::Unknown => false,
    }
}

fn expr_mentions(expr: &ConstExpr, name: Symbol) -> bool {
    match expr {
        ConstExpr::Param(p) => *p == name,
        ConstExpr::Call { args, .. } => args.iter().any(|a| expr_mentions(a, name)),
        ConstExpr::Lit(_) => false,
    }
}

/// The dispatch of a call that selected `impl_id`: its method named `method`,
/// at `impl_args` for the impl's binders. A method's own `<…>` binders follow
/// the impl's in its signature, and the call's `operands` (data-last, the
/// receiver last) pin them as arguments pin any type parameter (R11,
/// `crate::instantiate::pins_from_arguments`): `reduce<Acc>(init: Acc, …)` at
/// `init = 0` is `Acc = Int`. One no operand reaches stays its own variable,
/// and a stamp refuses it rather than guess.
pub(crate) fn impl_dispatch(
    impl_id: ImplId,
    method: Symbol,
    (impl_args, operands): (&[Ty], &[Ty]),
    signatures: &SignatureTable,
    interner: &Interner,
) -> Option<GenericInst> {
    let fn_id = interner.impl_method(impl_id, method)?;
    let sig = signatures.fn_signature(fn_id)?;
    let own = sig.type_params.get(impl_args.len()..).unwrap_or_default();
    let open = |v: TypeVarId| own.iter().any(|b| b.var() == Some(v));
    let pins = crate::instantiate::pins_from_arguments(&sig.params, operands, &open);
    let args = sig
        .type_params
        .iter()
        .enumerate()
        .map(|(i, b)| {
            impl_args.get(i).cloned().unwrap_or_else(|| {
                b.var().map_or(Ty::Unknown, |v| {
                    pins.iter()
                        .find(|(p, _)| *p == v)
                        .map_or(Ty::Var(v), |(_, t)| t.clone())
                })
            })
        })
        .collect();
    Some(GenericInst { fn_id, args })
}
