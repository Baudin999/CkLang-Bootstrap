//! The **container clause of §1.4** — one home for the bounded-container half
//! of CkLang's coercion law (`plan_values_02.md` §1.4), shared by both written
//! surfaces.
//!
//! §1.3 is explicit that there is only ONE operation here: "`let x: T = e`
//! coerces `e`'s value into the `T` slot. This is the *same* operation as the
//! coercion turbofish `e::T` — one coercion, two surfaces." So the fit test
//! cannot live inside either surface's reader: the turbofish path
//! ([`crate::value_turbofish`]) and the `let`-slot path
//! ([`crate::check_block`]) both call in here, and a change to the law changes
//! one function.
//!
//! The clause, verbatim from §1.4: a container coerces into a
//! **same-constructor, same-element-type** container whose bound differs, when
//! the source **measure** (§2 — a list's element count, a `String`'s UTF-8 byte
//! length) is `≤` the target bound; for a literal that is a
//! *construct-at-the-target-bound*, not a runtime copy. **Only the real measure
//! gates, never the bucket** — `[1, 2, 3]` measures 3 and fits `List<Int, 12>`,
//! even though it self-types `List<Int, 4>`. Over-measure is the one failure:
//! element-dropping is undefined, so there is no total machine operation and it
//! is a **type error (E0715)** — absence of an operation, never a range check.
//!
//! The **scalar** clause of §1.4 (`ireduce` / `sextend` / identity) lives in
//! [`crate::value_turbofish::coerce_scalar_into`], which is likewise the single
//! home for its half.

use crate::{ConstValue, Ty};

/// The bound `N` of a bounded container type — the sole [`Ty::Value`] argument
/// of `String<N>` / `List<Elem, N>` (and of any future bounded container: this
/// reads the *shape*, never a type name, so no constructor is special).
/// `None` for a type carrying no value argument.
pub(crate) fn container_bound(args: &[Ty]) -> Option<u64> {
    args.iter().find_map(|a| match a {
        Ty::Value {
            value: ConstValue::Int(n),
            ..
        } => Some(*n),
        _ => None,
    })
}

/// The element (non-bound) type arguments of a container type, in order — a
/// `List<Elem, N>`'s `Elem`, and nothing at all for a `String<N>`. The
/// "same-element-type" half of §1.4's container clause compares these.
fn element_args(args: &[Ty]) -> Vec<&Ty> {
    args.iter()
        .filter(|a| !matches!(a, Ty::Value { .. }))
        .collect()
}

/// The target's bound when coercing `source` (of exact §2 `measure`) into
/// `target` **over-measures** it — the E0715 case, and the only failure §1.4's
/// container clause has. `None` when the coercion is total, and equally when
/// this clause does not govern the pair at all:
///
/// - a different constructor (`List` into a `String` slot) or a different
///   element type is not a bound-only re-bound — a separate absence-of-operation
///   that this clause says nothing about;
/// - either side carrying no bound is not a bounded container.
///
/// The caller supplies the measure because the source *type* cannot: a literal's
/// self-type carries `bucket(measure)`, which over-states it (`[1, 2, 3]` is
/// `List<Int, 4>` but measures 3), and §1.4 gates on the real measure alone.
pub(crate) fn over_measured_bound(source: &Ty, measure: u64, target: &Ty) -> Option<u64> {
    let (
        Ty::Nominal {
            id: from,
            args: from_args,
        },
        Ty::Nominal {
            id: to,
            args: to_args,
        },
    ) = (source, target)
    else {
        return None;
    };
    // Same constructor, same element type — the bound is the only difference
    // this clause admits.
    if from != to || element_args(from_args) != element_args(to_args) {
        return None;
    }
    let bound = container_bound(to_args)?;
    (measure > bound).then_some(bound)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::TypeId;

    fn value(n: u64) -> Ty {
        Ty::Value {
            name: ck_hir::Symbol(0),
            ty: Box::new(Ty::Unknown),
            value: ConstValue::Int(n),
        }
    }

    fn list(id: TypeId, elem: Ty, bound: u64) -> Ty {
        Ty::nominal(id, vec![elem, value(bound)])
    }

    fn ids() -> (TypeId, TypeId) {
        (TypeId(0), TypeId(1))
    }

    #[test]
    fn under_measure_is_total() {
        let (list_id, elem_id) = ids();
        let elem = Ty::nominal(elem_id, Vec::new());
        // `[1, 2, 3]` self-types `List<Elem, 4>` (the bucket) but MEASURES 3, so
        // it coerces into a `List<Elem, 3>` slot: the real measure gates.
        assert_eq!(
            over_measured_bound(&list(list_id, elem.clone(), 4), 3, &list(list_id, elem, 3)),
            None
        );
    }

    #[test]
    fn over_measure_reports_the_target_bound() {
        let (list_id, elem_id) = ids();
        let elem = Ty::nominal(elem_id, Vec::new());
        assert_eq!(
            over_measured_bound(&list(list_id, elem.clone(), 8), 8, &list(list_id, elem, 2)),
            Some(2)
        );
    }

    #[test]
    fn a_different_element_type_is_not_a_re_bound() {
        let (list_id, elem_id) = ids();
        let other = TypeId(2);
        assert_eq!(
            over_measured_bound(
                &list(list_id, Ty::nominal(elem_id, Vec::new()), 8),
                8,
                &list(list_id, Ty::nominal(other, Vec::new()), 2)
            ),
            None
        );
    }

    #[test]
    fn a_different_constructor_is_not_a_re_bound() {
        let (list_id, elem_id) = ids();
        let string_id = TypeId(3);
        assert_eq!(
            over_measured_bound(
                &list(list_id, Ty::nominal(elem_id, Vec::new()), 8),
                8,
                &Ty::nominal(string_id, vec![value(2)])
            ),
            None
        );
    }

    #[test]
    fn a_string_is_the_same_law_with_no_element_arg() {
        let string_id = TypeId(3);
        let short = Ty::nominal(string_id, vec![value(2)]);
        let long = Ty::nominal(string_id, vec![value(64)]);
        // 2 bytes into `String<64>`: total.
        assert_eq!(over_measured_bound(&short, 2, &long), None);
        // 11 bytes into `String<2>`: over-measure.
        assert_eq!(over_measured_bound(&long, 11, &short), Some(2));
    }
}
