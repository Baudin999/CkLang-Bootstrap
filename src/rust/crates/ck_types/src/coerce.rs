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

use ck_diag::Diagnostic;
use ck_hir::Interner;
use ck_span::Span;

use crate::diag::{e0714, e0715, e0764, e0765};
use crate::{ConstValue, Ty, scalar};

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
    let bound = rebound_target_bound(source, target)?;
    (measure > bound).then_some(bound)
}

/// The target's bound when §1.4's container clause **governs** the pair
/// `source → target` at all — same constructor, same element types, and a
/// bound on the target to gate against. `None` says the clause is silent about
/// this pair (a different constructor, a different element type, or an
/// unbounded side), which is not the same as saying the coercion is total: the
/// caller keeps whatever answer it had.
///
/// Split out of [`over_measured_bound`] because two questions hang on it and
/// only one of them needs a measure. *Does this clause govern?* is what a
/// coercion **surface** asks before it retypes a value; *does the value fit?*
/// is what it asks after. One reader answers both, so a change to what counts
/// as a re-bound cannot move one and leave the other behind.
pub(crate) fn rebound_target_bound(source: &Ty, target: &Ty) -> Option<u64> {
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
    container_bound(to_args)
}

/// The **measure the compiler has** for a value whose content it cannot read —
/// the value's own declared bound.
///
/// §1.4 gates a container re-bound on the source's *measure*, and a literal
/// hands its exact one straight over ([`crate::check_lit`]'s `literal_measure`).
/// Every other value — a local, a call result, a `++` — has no measure at
/// compile time; what the compiler holds instead is the bound, the largest
/// content the value could carry. Reading the bound as the measure is
/// conservative in the only direction that is safe: a widening still fits
/// (`String<64>` into `String<128>`: `64 ≤ 128`), and a narrowing the compiler
/// cannot prove is refused rather than assumed.
pub(crate) fn declared_measure(source: &Ty) -> Option<u64> {
    match source {
        Ty::Nominal { args, .. } => container_bound(args),
        _ => None,
    }
}

/// The measure a **slot** fit-gates on, given whatever literal measure the
/// surface was able to read off the value — the composition of the two answers
/// above, and the reason it lives here rather than in either surface.
///
/// The order is not a preference, it is a strictness ordering: a literal's
/// measure is the EXACT §2 count and is never larger than the type's bound
/// (`[1, 2, 3]` measures 3 and self-types `List<Elem, 4>`), so reading it first
/// admits every coercion the declared bound would admit and more. Falling back
/// to [`declared_measure`] is what makes the gate total — a value with no
/// literal to read is not thereby unmeasured, it is measured by the largest
/// content it could carry.
///
/// `None` only when neither answer exists: a scalar, or an unbounded nominal.
/// The caller reports nothing, which is correct — a scalar coercion is total by
/// construction (`ireduce` never fails, §1.5) and an unbounded source is not a
/// container this clause governs.
pub(crate) fn slot_measure(literal: Option<u64>, source: &Ty) -> Option<u64> {
    literal.or_else(|| declared_measure(source))
}

/// §1.4's container clause applied to a value the checker cannot measure — the
/// **identity retype** of `plan_values_02.md` §5's ≤1-instruction coercion law:
///
/// > an identity retype — a coercion between two types whose lowered word
/// > layout is identical (`ValueRepr` equality; e.g. the `String<6> →
/// > String<64>` widening: the same `(position, len)` pair, the bound is
/// > type-level only) — is **zero** instructions and lowers as a no-op.
/// > Fit-gating (§1.4, one-way widening) is checked before lowering; the
/// > lowering itself changes nothing.
///
/// So the reshape costs nothing and the whole operation is this fit gate.
/// Returns the written `target` when the coercion is total, `Ty::Unknown` on
/// over-measure (**E0715** — over-measure has no operation), and `source`
/// untouched when this clause does not govern the pair, so a caller that has
/// another law to apply still gets its value back.
///
/// This is the *bound-only* re-bound §5 keeps in the compiler. The one it
/// permanently does not — "an inline-capacity container re-bound, a copy loop
/// over a dynamic length" — is a different pair: it changes the word layout,
/// so [`rebound_target_bound`] never admits it and it falls out here as "not
/// governed", never as a silent copy.
pub(crate) fn coerce_container_into(
    source: Ty,
    target: &Ty,
    target_span: Span,
    interner: &Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    // A value is never a literal here (a literal list reads its own target,
    // `coerce_list_literal`), so a differing element type has no operation.
    if element_mismatch(&source, target) {
        diagnostics.push(e0765(&source, target, target_span, interner));
        return Ty::Unknown;
    }
    let (Some(bound), Some(measure)) = (
        rebound_target_bound(&source, target),
        declared_measure(&source),
    ) else {
        return source;
    };
    if measure > bound {
        diagnostics.push(e0715(
            usize::try_from(measure).unwrap_or(usize::MAX),
            bound,
            target_span,
        ));
        return Ty::Unknown;
    }
    target.clone()
}

/// The **known-value clause** (owner ruling 2026-09-29): a value the compiler
/// knows ([`crate::known_value`]) coerced into an integer scalar `target` must
/// fit it. Pushes **E0764** and returns `true` when it does not; returns
/// `false` when the value fits or `target` is no integer-accepting leaf (a
/// float, `Bool`, a nominal: another clause's business).
///
/// One clause for every spelling of the one coercion: the `let` slot
/// (`let x: u8 = 258`), the `::` surface (`258::u8`, `(250 + 8)::u8`), and each
/// element of a list literal ([`coerce_list_literal`]), and an operator whose
/// known exact answer does not fit its own type. The fit test itself is
/// [`ck_hir::LeafRepr::holds_int`], the law the `const` admission reads too.
pub(crate) fn refuse_unfit_known(
    value: i128,
    target: &Ty,
    span: Span,
    interner: &Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    if !scalar::accepts_int_literal(target, interner) {
        return false;
    }
    let Some(repr) = scalar::leaf_repr_of(target, interner) else {
        return false;
    };
    let Some(range) = repr.int_range() else {
        return false;
    };
    if repr.holds_int(value) {
        return false;
    }
    diagnostics.push(e0764(value, target, range, span, interner));
    true
}

/// What the element-wise coercion reads off one element of a list literal.
pub(crate) struct LiteralElement {
    /// The element's synthesized (self-)type.
    pub(crate) ty: Ty,
    /// The element's source span, where its refusal lands.
    pub(crate) span: Span,
    /// The element's value when the compiler knows it.
    pub(crate) known: Option<i64>,
    /// The element's exact §2 measure when it is a literal container.
    pub(crate) measure: Option<u64>,
}

/// The element type `T` of a bounded container type `List<T, N>`: its first
/// non-value argument. `None` for a type with no element (`String<N>`), and
/// for anything that is not a nominal.
pub(crate) fn element_ty(ty: &Ty) -> Option<&Ty> {
    let Ty::Nominal { args, .. } = ty else {
        return None;
    };
    element_args(args).into_iter().next()
}

/// Coerce a **list literal** into a written `List<T, N>` target, element by
/// element (owner rulings 2026-09-29): the ONE law behind both spellings,
/// `let xs: List<byte, 4> = [1, 2, 3, 4]` and `[1, 2, 3, 4]::List<byte, 4>`.
///
/// Each element coerces into `T` exactly as a scalar coerces into its slot:
/// an element already of type `T` passes; a same-class scalar converts
/// ([`scalar::same_class`]) and, when its value is known, must fit
/// ([`refuse_unfit_known`], **E0764**); a container re-binds under
/// [`over_measured_bound`] (**E0715**); anything else has no operation and is
/// **E0714**. The element count must fit `N` (**E0715**, on `fit_span`).
///
/// Returns the written `target`, or `Ty::Unknown` on over-measure. A target
/// that is no bounded container is returned as written: the caller decides
/// what a wrong-class target means on its surface.
pub(crate) fn coerce_list_literal(
    elements: &[LiteralElement],
    target: &Ty,
    fit_span: Span,
    interner: &Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> Ty {
    let (Some(elem_ty), Some(bound)) = (
        element_ty(target),
        match target {
            Ty::Nominal { args, .. } => container_bound(args),
            _ => None,
        },
    ) else {
        return target.clone();
    };
    for element in elements {
        coerce_element(element, elem_ty, interner, diagnostics);
    }
    if elements.len() as u64 > bound {
        diagnostics.push(e0715(elements.len(), bound, fit_span));
        return Ty::Unknown;
    }
    target.clone()
}

/// One element of [`coerce_list_literal`]. An `Unknown` element already
/// carries its own diagnostic and absorbs.
fn coerce_element(
    element: &LiteralElement,
    to: &Ty,
    interner: &Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let from = &element.ty;
    if matches!(from, Ty::Unknown) {
        return;
    }
    if crate::assignable(from, to) || scalar::same_class(from, to, interner) {
        if let Some(value) = element.known {
            refuse_unfit_known(i128::from(value), to, element.span, interner, diagnostics);
        }
        return;
    }
    if rebound_target_bound(from, to).is_some() {
        if let Some(measure) = slot_measure(element.measure, from)
            && let Some(bound) = over_measured_bound(from, measure, to)
        {
            diagnostics.push(e0715(
                usize::try_from(measure).unwrap_or(usize::MAX),
                bound,
                element.span,
            ));
        }
        return;
    }
    diagnostics.push(e0714(from, to, element.span, interner));
}

/// Whether `source` and `target` are the same container constructor with
/// element types that differ (`List<Int, 4>` against `List<byte, 4>`). No
/// operation converts such a value unless it is a literal
/// ([`coerce_list_literal`]); the surfaces refuse it with **E0765**. `false`
/// for any other pair, including an element that is merely assignable.
pub(crate) fn element_mismatch(source: &Ty, target: &Ty) -> bool {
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
        return false;
    };
    if from != to {
        return false;
    }
    let (from_elems, to_elems) = (element_args(from_args), element_args(to_args));
    from_elems.len() != to_elems.len()
        || from_elems
            .iter()
            .zip(&to_elems)
            .any(|(f, t)| !crate::assignable(f, t))
}

/// The remedy clause for a boundary refusal whose two types differ **only in
/// their size bound** — appended to [`crate::diag::e0702`] and [`crate::diag::e0722`], empty for every
/// other pair.
///
/// Strict-in/strict-out (`plan_values_02.md` §1a) is settled law and the
/// refusal is correct, but the *message* was leaving the reader at a dead end:
/// "argument has type `String<2>`, parameter declared with type `String<64>`"
/// names two types the author never wrote, over an alias whose bound is
/// invisible at the spelling they did write (bare `String` IS `String<64>`),
/// and offers nothing to do about it. The obvious wrong conclusions — that the
/// alias is broken, or that `String` literals cannot cross a boundary — are
/// both reachable from that sentence and neither is true. §1a is explicit that
/// the call-site verbosity is "accepted, not a defect to fix"; a diagnostic
/// that does not name the verbose spelling is what makes it feel like one.
///
/// [`crate::diag::e0749`] already sets this precedent for the
/// homogeneous-trait tie ("Coerce one operand to the other's size with the
/// letter form"), and this is the same advice at the two boundary sites. The
/// clause says "a boundary" rather than "the `fn` boundary" because [`crate::diag::e0702`]
/// also serves RECORD CONSTRUCTION, which is strict for the same §1a reason —
/// a field's type is written in the declaration, not at the site — and an
/// actor's state block desugars into exactly that
/// (`an_actor_state_slot_does_not_coerce_a_string`).
///
/// **Only offered when the coercion would actually be accepted.** The clause
/// asks [`crate::coerce`] the same two questions the coercion surfaces ask —
/// does §1.4's container clause govern this pair, and does the source fit — so
/// a narrowing (which the turbofish refuses with E0715) is never suggested.
/// Advice that trades one error for another is worse than none.
///
/// **The parentheses are the SPELLING THAT ALWAYS PARSES, not style.** They
/// used to be mandatory — `x::String<64>` was a parse error until the coercion
/// tail landed (`Grammar.ckx` · `coercion_tail`,
/// `coercion_turbofish_with_type_arguments_on_an_identifier`) — and on a local,
/// a field, an index or a call they now come off. They stay in the message
/// because `value` stands for whatever the author actually wrote at the site,
/// and two shapes still need the wrapper: an OPERATOR expression, where the
/// tail would otherwise bind to the last operand alone (`a + b::String<64>`),
/// and a coercion that is then continued, because `(`, `.` and `[` are outside
/// the tail's follow set. A message must not print a spelling the compiler
/// would then reject, and one remedy right everywhere beats two each right
/// somewhere.
pub(crate) fn rebound_hint(from: &Ty, to: &Ty, interner: &Interner) -> String {
    let (Some(bound), Some(measure)) = (rebound_target_bound(from, to), declared_measure(from))
    else {
        return String::new();
    };
    if measure > bound {
        return String::new();
    }
    format!(
        " — the two differ only in their size bound, and a boundary coerces \
         nothing in either direction; coerce at the site with \
         `(value)::{target}`",
        target = crate::check_util::render_ty(to, interner),
    )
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

    /// Any span: these tests read the diagnostic's CODE, never its location.
    fn span() -> Span {
        Span::empty(ck_span::FileId(0), ck_span::BytePos(0))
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

    /// The measure a value the checker cannot read hands over is its own
    /// bound — the conservative reading that makes a widening total and an
    /// unprovable narrowing an error.
    #[test]
    fn an_unmeasurable_value_measures_its_own_bound() {
        let string_id = TypeId(3);
        assert_eq!(
            declared_measure(&Ty::nominal(string_id, vec![value(128)])),
            Some(128)
        );
        // No bound to read: a scalar leaf, and anything else unbounded.
        assert_eq!(declared_measure(&Ty::nominal(TypeId(9), Vec::new())), None);
        assert_eq!(declared_measure(&Ty::Unknown), None);
    }

    /// The widening arm: `String<2>` into `String<64>` is `2 <= 64`, so the
    /// coercion is total and its result is the WRITTEN target.
    #[test]
    fn a_container_widens_into_the_written_target() {
        let string_id = TypeId(3);
        let short = Ty::nominal(string_id, vec![value(2)]);
        let long = Ty::nominal(string_id, vec![value(64)]);
        let mut diagnostics = Vec::new();
        let got = coerce_container_into(short, &long, span(), &Interner::new(), &mut diagnostics);
        assert_eq!(got, long);
        assert!(diagnostics.is_empty());
    }

    /// The refusing arm, and the one that keeps this a GATE rather than a
    /// silent retype: `String<128>` into `String<64>` over-measures by the only
    /// measure the compiler has, so it is E0715 and the result absorbs.
    #[test]
    fn a_container_narrowing_is_e0715() {
        let string_id = TypeId(3);
        let wide = Ty::nominal(string_id, vec![value(128)]);
        let narrow = Ty::nominal(string_id, vec![value(64)]);
        let mut diagnostics = Vec::new();
        let got = coerce_container_into(wide, &narrow, span(), &Interner::new(), &mut diagnostics);
        assert_eq!(got, Ty::Unknown);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, "E0715");
    }

    /// A pair this clause does not govern comes back UNTOUCHED, with no
    /// diagnostic — the caller still has its own law to apply, and a silent
    /// retype here would be the very divergence the clause exists to delete.
    #[test]
    fn an_ungoverned_pair_is_returned_unchanged() {
        let (list_id, elem_id) = ids();
        let string_id = TypeId(3);
        let source = list(list_id, Ty::nominal(elem_id, Vec::new()), 4);
        let target = Ty::nominal(string_id, vec![value(64)]);
        let mut diagnostics = Vec::new();
        let got = coerce_container_into(
            source.clone(),
            &target,
            span(),
            &Interner::new(),
            &mut diagnostics,
        );
        assert_eq!(got, source);
        assert!(diagnostics.is_empty());
    }

    /// The `let` slot's own composition: a literal hands over its EXACT count,
    /// which is never larger than the bucket its type carries, so reading it
    /// first is the strictly-more-admitting answer. `[1, 2, 3]` self-types
    /// `List<Elem, 4>` and measures 3.
    #[test]
    fn a_literal_measure_wins_over_the_declared_bound() {
        let (list_id, elem_id) = ids();
        let elem = Ty::nominal(elem_id, Vec::new());
        let source = list(list_id, elem, 4);
        assert_eq!(slot_measure(Some(3), &source), Some(3));
    }

    /// The arm this whole fallback exists for: no literal to read, so the value
    /// is measured by the largest content it could carry. Before 2026-08-18 the
    /// `let` slot returned early here and the annotation was taken verbatim.
    #[test]
    fn no_literal_measure_falls_back_to_the_declared_bound() {
        let (list_id, elem_id) = ids();
        let elem = Ty::nominal(elem_id, Vec::new());
        assert_eq!(slot_measure(None, &list(list_id, elem, 10)), Some(10));
    }

    /// Neither answer exists — a scalar leaf, an unbounded nominal — so the
    /// caller reports nothing. A scalar coercion is total by construction and an
    /// unbounded source is not a container this clause governs.
    #[test]
    fn an_unbounded_source_with_no_literal_has_no_slot_measure() {
        assert_eq!(
            slot_measure(None, &Ty::nominal(TypeId(9), Vec::new())),
            None
        );
        assert_eq!(slot_measure(None, &Ty::Unknown), None);
    }

    /// The composed refusal, end to end and in the `List` shape the fix was
    /// earned by: `xs.take(i) ++ [v] ++ xs.drop(i + 1)` computes `List<Elem, 10>`
    /// and has no literal, so it measures 10, and 10 into a `List<Elem, 4>` slot
    /// is over-measure — the same E0715 the turbofish surface raises for the same
    /// pair (`a_container_narrowing_is_e0715`).
    #[test]
    fn an_unmeasurable_narrowing_over_measures_its_slot() {
        let (list_id, elem_id) = ids();
        let elem = Ty::nominal(elem_id, Vec::new());
        let source = list(list_id, elem.clone(), 10);
        let target = list(list_id, elem, 4);
        let measure = slot_measure(None, &source).expect("a bounded source measures its bound");
        assert_eq!(over_measured_bound(&source, measure, &target), Some(4));
    }

    /// The other direction of the same composition, and the reason the fallback
    /// is conservative rather than blunt: a WIDENING still fits, so
    /// `let s: String<128> = <a String<64>>` stays silent. A gate that refused
    /// here would have made every legal widening an error.
    #[test]
    fn an_unmeasurable_widening_is_still_total() {
        let string_id = TypeId(3);
        let source = Ty::nominal(string_id, vec![value(64)]);
        let target = Ty::nominal(string_id, vec![value(128)]);
        let measure = slot_measure(None, &source).expect("a bounded source measures its bound");
        assert_eq!(over_measured_bound(&source, measure, &target), None);
    }

    /// Equal bounds are the overwhelmingly common `let x: String = <a String>`,
    /// and `measure > bound` is strict, so they pass — the gate refuses only a
    /// genuine narrowing, never an identity re-bound.
    #[test]
    fn an_unmeasurable_identity_rebound_is_total() {
        let string_id = TypeId(3);
        let same = Ty::nominal(string_id, vec![value(64)]);
        let measure = slot_measure(None, &same).expect("a bounded source measures its bound");
        assert_eq!(over_measured_bound(&same, measure, &same), None);
    }

    /// The slot measure does NOT decide whether the clause governs: a source and
    /// target of different element types still fall out at
    /// [`rebound_target_bound`], so the fallback cannot manufacture a refusal for
    /// a pair §1.4 says nothing about.
    #[test]
    fn the_fallback_does_not_widen_what_the_clause_governs() {
        let (list_id, elem_id) = ids();
        let source = list(list_id, Ty::nominal(elem_id, Vec::new()), 10);
        let target = list(list_id, Ty::nominal(TypeId(2), Vec::new()), 4);
        let measure = slot_measure(None, &source).expect("a bounded source measures its bound");
        assert_eq!(over_measured_bound(&source, measure, &target), None);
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

    /// Owner ruling 2026-09-29: a `List<Int, 4>` VALUE into a `List<byte, 4>`
    /// slot has no operation, so the pair is a mismatch both surfaces refuse
    /// (E0765; the rendered refusal is pinned by the capability cells, which
    /// have the type names these hand-built ids lack).
    #[test]
    fn a_list_value_of_another_element_type_is_a_mismatch() {
        let (list_id, elem_id) = ids();
        let source = list(list_id, Ty::nominal(elem_id, Vec::new()), 4);
        let target = list(list_id, Ty::nominal(TypeId(2), Vec::new()), 4);
        assert!(element_mismatch(&source, &target));
    }

    /// The bound-only re-bound and a different constructor are NOT element
    /// mismatches: the first is §1.4's container clause, the second is no
    /// container pair at all.
    #[test]
    fn a_bound_only_rebound_is_no_element_mismatch() {
        let (list_id, elem_id) = ids();
        let elem = Ty::nominal(elem_id, Vec::new());
        let four = list(list_id, elem.clone(), 4);
        assert!(!element_mismatch(&four, &list(list_id, elem, 8)));
        assert!(!element_mismatch(
            &four,
            &Ty::nominal(TypeId(3), vec![value(4)])
        ));
    }
}
