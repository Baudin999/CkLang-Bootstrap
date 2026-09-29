//! The **bound-free parameter** — `docs/05-control.md`, rulings 2 and 3.
//!
//! `fn count(xs: List<byte>)` leaves `List`'s `size` argument off. Only a
//! parameter may, because only a parameter has a caller whose argument type
//! carries the number. Two facts follow, and both live here:
//!
//! - **Ruling 2, admission.** A bound-free parameter accepts every bound:
//!   `List<byte, 8>` passes where `List<byte>` is declared
//!   ([`param_accepts`]). It is a parameter rule, not an [`assignable`] case: a
//!   `let` or a field typed `List<byte>` has no caller and stays refused
//!   (Law 1).
//! - **Ruling 3, the read.** `xs.size` on a bound-free parameter types as the
//!   parameter's declared type (`Size`) and is recorded as a
//!   [`BoundRead::Param`]. The number is the caller's, so the body is a
//!   template: the driver stamps one copy per distinct argument type
//!   ([`crate::TypeckResults::bound_stamped`] settles each read to a
//!   [`BoundRead::Folded`] literal). On a sized receiver (`List<Int, 8>`) the
//!   read folds at once. Either way no word of the value is touched: a `List`
//!   holds no bound.

use ck_hir::{ExprId, ExprKind, Interner, LocalId, Resolution, Symbol};

use crate::check::Walker;
use crate::{ConstValue, Ty, assignable};

/// One read of a type's VALUE PARAMETER (`xs.size`), as the walker resolved it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundRead {
    /// The receiver's type carries the number (`List<Int, 8>` gives `8`):
    /// lowering emits it as a literal.
    Folded(u64),
    /// The receiver is the bound-free parameter bound to `local`, and `name`
    /// is the value parameter its type leaves off. Only a stamp can settle it.
    Param {
        /// The parameter's local.
        local: LocalId,
        /// The value parameter read (`size`).
        name: Symbol,
    },
    /// The receiver's type carries a bound its signature reads off a
    /// parameter (`xs: List<Int, count>`, then `xs.size` is `count`): the
    /// caller supplies the number and a stamp settles it
    /// ([`crate::TypeckResults::param_stamped`]).
    Sig(crate::ParamBound),
    /// The receiver's type carries a value binder of the enclosing impl
    /// (`c: List<T, n>` inside `impl<T> Firsts<List<T, n>, T>`, then `c.size`
    /// is `n`): symbolic in the template, and each stamp of the method, keyed
    /// by `n`, settles it ([`crate::TypeckResults::stamped`]).
    Binder(Symbol),
}

/// The VALUE parameter slots `ty` leaves unfilled, as `(slot, name)` — empty
/// unless `ty` is a nominal whose missing arguments are all value parameters.
/// `List<byte>` answers `[(1, size)]`; `List<byte, 8>` and a bare `c: List`
/// (its element type is missing too) answer nothing.
#[must_use]
pub fn bound_free_slots(ty: &Ty, interner: &Interner) -> Vec<(usize, Symbol)> {
    let Ty::Nominal { id, args } = ty else {
        return Vec::new();
    };
    let params = interner.generic_params(*id);
    let Some(missing) = params.get(args.len()..) else {
        return Vec::new();
    };
    if !missing
        .iter()
        .all(|p| matches!(p.kind, ck_hir::ParamKind::Value { .. }))
    {
        return Vec::new();
    }
    missing
        .iter()
        .enumerate()
        .map(|(k, p)| (args.len() + k, p.name))
        .collect()
}

/// The runtime shape of a bound-free parameter type: the representation its
/// `newtype` declares (`List`'s `(| position: usize, len: usize |)`). That is
/// what the activation holds; the elements live in the caller's plex, so a
/// bound-free parameter's frame slot is priced at this and nothing more. `None`
/// for a type that is not bound-free or declares no representation.
pub(crate) fn runtime_shape(
    ty: &Ty,
    field_types: &crate::FieldTypeTable,
    interner: &Interner,
) -> Option<Ty> {
    if bound_free_slots(ty, interner).is_empty() {
        return None;
    }
    let Ty::Nominal { id, .. } = ty else {
        return None;
    };
    crate::field_access::newtype_rep_ty(*id, field_types, interner)
}

/// May an argument of type `arg` fill a parameter declared `param`? Every
/// [`assignable`] pair, plus ruling 2: a bound-free `param` accepts the same
/// nominal with the same leading arguments and any bound after them.
///
/// The extra arguments must all be [`Ty::Value`]s, and a `Ty::Value` only ever
/// fills a value parameter, so the declaration need not be consulted: the
/// arguments `param` omits are exactly the bounds.
#[must_use]
pub fn param_accepts(arg: &Ty, param: &Ty) -> bool {
    if assignable(arg, param) {
        return true;
    }
    let (
        Ty::Nominal {
            id: arg_id,
            args: arg_args,
        },
        Ty::Nominal {
            id: param_id,
            args: param_args,
        },
    ) = (arg, param)
    else {
        return false;
    };
    arg_id == param_id
        && param_args.len() < arg_args.len()
        && arg_args[..param_args.len()] == param_args[..]
        && arg_args[param_args.len()..]
            .iter()
            .all(|a| matches!(a, Ty::Value { .. }))
}

/// The number a value parameter named `name` carries in `ty`, if `ty` fills it
/// with an integer (`List<Int, 8>`'s `size` is `8`).
#[must_use]
pub(crate) fn value_arg(ty: &Ty, name: Symbol) -> Option<u64> {
    let Ty::Nominal { args, .. } = ty else {
        return None;
    };
    args.iter().find_map(|a| match a {
        Ty::Value {
            name: n,
            value: ConstValue::Int(v),
            ..
        } if *n == name => Some(*v),
        _ => None,
    })
}

/// Type `receiver.field` as ruling 3's read off a bound-free PARAMETER, and
/// record it against `access`. `None` (the caller's E0718 stands) unless the
/// receiver is a direct reference to one of this fn's parameters, `field` names
/// a value parameter its type leaves off, and that parameter's declared type
/// resolves. A `let` of a bound-free type is not a parameter and gets nothing.
pub(crate) fn param_bound_read(
    cx: &mut Walker<'_>,
    access: ExprId,
    receiver: ExprId,
    recv_ty: &Ty,
    field: Symbol,
) -> Option<Ty> {
    let ExprKind::Ref(Resolution::Local(local)) = cx.body.expr(receiver).kind else {
        return None;
    };
    if !cx.results.param_locals.contains(&Some(local)) {
        return None;
    }
    let Ty::Nominal { id, .. } = recv_ty else {
        return None;
    };
    let (slot, _) = bound_free_slots(recv_ty, cx.interner)
        .into_iter()
        .find(|(_, name)| *name == field)?;
    let param = cx.interner.generic_params(*id).get(slot).copied();
    let (_, declared) = crate::lift::value_param_binding(param.as_ref(), cx.scope, cx.interner);
    if matches!(declared, Ty::Unknown) {
        return None;
    }
    cx.results
        .bound_reads
        .insert(access, BoundRead::Param { local, name: field });
    Some(declared)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::{GenericParamDecl, ParamKind, TypeData, TypeId};
    use ck_span::{BytePos, FileId, Span};

    fn ty(interner: &mut Interner, name: &str) -> TypeId {
        let name = interner.intern(name);
        interner.alloc_type(TypeData {
            name,
            span: Span::new(FileId(0), BytePos(0), BytePos(0)),
        })
    }

    /// `List<T, size: Size>` and two element types, registered as N1 does.
    fn list_world() -> (Interner, TypeId, Ty, Ty, Symbol) {
        let mut interner = Interner::new();
        let list = ty(&mut interner, "List");
        let (t, size, size_ty) = (
            interner.intern("T"),
            interner.intern("size"),
            interner.intern("Size"),
        );
        interner.register_type_params(
            list,
            vec![
                GenericParamDecl {
                    name: t,
                    kind: ParamKind::Type,
                },
                GenericParamDecl {
                    name: size,
                    kind: ParamKind::Value { ty: size_ty },
                },
            ],
        );
        let byte = Ty::nominal(ty(&mut interner, "byte"), Vec::new());
        let int = Ty::nominal(ty(&mut interner, "Int"), Vec::new());
        (interner, list, byte, int, size)
    }

    fn sized(list: TypeId, elem: &Ty, size: Symbol, n: u64) -> Ty {
        Ty::nominal(
            list,
            vec![
                elem.clone(),
                Ty::Value {
                    name: size,
                    ty: Box::new(Ty::Unit),
                    value: ConstValue::Int(n),
                },
            ],
        )
    }

    #[test]
    fn a_bound_free_parameter_accepts_every_bound_of_its_element() {
        let (_, list, byte, int, size) = list_world();
        let free = Ty::nominal(list, vec![byte.clone()]);
        assert!(param_accepts(&sized(list, &byte, size, 8), &free));
        assert!(param_accepts(&sized(list, &byte, size, 32), &free));
        assert!(param_accepts(&free, &free));
        // The element stays invariant.
        assert!(!param_accepts(&sized(list, &int, size, 8), &free));
        // Only the parameter may leave the bound off: a bound-free value does
        // not fill a sized slot, and two bounds are two types.
        assert!(!param_accepts(&free, &sized(list, &byte, size, 8)));
        assert!(!param_accepts(
            &sized(list, &byte, size, 4),
            &sized(list, &byte, size, 8)
        ));
    }

    #[test]
    fn only_a_missing_value_parameter_makes_a_type_bound_free() {
        let (interner, list, byte, _, size) = list_world();
        assert_eq!(
            bound_free_slots(&Ty::nominal(list, vec![byte.clone()]), &interner),
            vec![(1, size)]
        );
        assert!(bound_free_slots(&sized(list, &byte, size, 8), &interner).is_empty());
        // A bare `List` is missing its element too: the runtime shape of an
        // impl method's `c: List`, not ruling 2's bound-free parameter.
        assert!(bound_free_slots(&Ty::nominal(list, Vec::new()), &interner).is_empty());
    }

    #[test]
    fn a_value_argument_answers_its_number_by_name() {
        let (mut interner, list, byte, _, size) = list_world();
        let other = interner.intern("other");
        assert_eq!(value_arg(&sized(list, &byte, size, 8), size), Some(8));
        assert_eq!(value_arg(&sized(list, &byte, size, 8), other), None);
        assert_eq!(value_arg(&Ty::nominal(list, vec![byte]), size), None);
    }
}
