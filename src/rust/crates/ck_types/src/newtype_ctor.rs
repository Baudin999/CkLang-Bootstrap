//! `newtype`-constructor typing — the construction half of the newtype
//! convention (`Types.ck`, TWO CONVENTIONS: `N(r)` builds a value from its
//! representation `r`, the surface twin of the `v.value` rep accessor).
//!
//! A **called** newtype name (`String((| pos, len |))`) lowers to `Call {
//! callee: Ref(Resolution::Item(ItemRef::Type(id))), args }`. Outside callee
//! position a bare type name synthesizes `Unknown` (`check.rs`'s value-position
//! `Item(_)` arm); in callee position that would fail soft with no error. This
//! module gives the callee its **constructor type**: `Fn(R) -> N`, where `R` is
//! the newtype's representation (the SAME [`Ty::NamedTuple`] the `.value`
//! accessor reads — [`crate::field_access::newtype_rep_ty`]) and `N` is the
//! newtype at its bare-name default bound (`String` → `String<64>`,
//! [`crate::lift::nominal_default_ty`]). The ordinary call machinery (E0701
//! arity / E0702 argument mismatch) then types the construction, so `N(r)` with
//! a wrong-typed rep argument DIAGNOSES like any other call.
//!
//! ONE generic law, no bespoke constructor: a newtype value already lowers to
//! exactly its rep's words (`plan_values_02.md` §4a), so construction is a
//! zero-instruction identity retype in the lowering pass — this module only
//! settles the TYPE. A callee whose `id` carries no rep (a record, a `data`, a
//! bare `newtype List<T, size>`) returns `None` and keeps the prior fail-soft
//! path: a type used as a value is not a constructor.

use ck_hir::{ExprId, ExprKind, ItemRef, Resolution, TypeId};

use crate::Ty;
use crate::check::Walker;

/// The **constructor type** of a call's callee, if the callee is a type or
/// variant reference in callee position — the one dispatch `check.rs::synth_call`
/// consults before falling through to the ordinary reference synthesis. Two
/// disjoint forks, keyed on the callee's [`Resolution`] (a type name and a
/// variant name never share a resolution, so the arms are parallel, not a
/// precedence):
///
/// - a **newtype** name (`Item(Type)`) synthesizes `Fn(R) -> N`
///   ([`synth_newtype_ctor`]) — the `Types.ck` convention's construction twin of
///   the `v.value` rep accessor. A rep-less type callee yields `None`.
/// - a **`data` variant** (`Variant`) synthesizes `Fn(payload…) -> ParentUnion`
///   ([`crate::variant_ctor::synth_variant_ctor`]). A payload-free variant is
///   `None` (a bare value, not a call — ⇒ E0704 downstream).
///
/// `None` for every other callee (a `fn` ref, a local, `Unresolved`), which
/// keeps the bare-value path unchanged.
pub(crate) fn synth_call_ctor(cx: &mut Walker<'_>, callee: ExprId) -> Option<Ty> {
    match cx.body.expr(callee).kind {
        ExprKind::Ref(Resolution::Item(ItemRef::Type(id))) => synth_newtype_ctor(cx, id),
        ExprKind::Ref(Resolution::Variant(vid)) => {
            crate::variant_ctor::synth_variant_ctor(cx, vid, callee)
        }
        _ => None,
    }
}

/// Synthesize the constructor `Fn(R) -> N` for a newtype `id` in **callee
/// position**. `None` when `id` carries no rep — the caller falls back to the
/// ordinary reference synthesis (a bare type in value position ⇒ `Unknown`),
/// keeping every non-newtype type callee exactly as it was.
pub(crate) fn synth_newtype_ctor(cx: &mut Walker<'_>, id: TypeId) -> Option<Ty> {
    // The rep type — the one law shared with the `v.value` read accessor, so a
    // value's construction argument and its rep read are, by construction, the
    // same [`Ty::NamedTuple`]. `None` (no rep) short-circuits the whole fork.
    let rep = crate::field_access::newtype_rep_ty(id, cx.field_types, cx.interner)?;
    // The result: the newtype at its bare-name default bound, identical to what
    // a bare `N` annotation lifts to — so `let s: String = String(r)` binds with
    // no coercion (`String` and the constructor result are both `String<64>`).
    let ret = crate::lift::nominal_default_ty(id, cx.scope, cx.interner);
    Some(Ty::func(vec![rep], ret))
}
