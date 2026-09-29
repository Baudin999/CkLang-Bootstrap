//! `newtype`-constructor typing — the construction half of the newtype
//! convention (`Types.ck`, TWO CONVENTIONS: `N(r)` builds a value from its
//! representation `r`, the surface twin of the `v.value` rep accessor).
//!
//! A **called** newtype name (`String((| pos, len |))`) lowers to `Call {
//! callee: Ref(Resolution::Item(ItemRef::Type(id))), args }`. Outside callee
//! position a bare type name synthesizes `Unknown` (`check.rs`'s value-position
//! `Item(_)` arm); in callee position that would fail soft with no error. This
//! module gives the callee its **constructor type**: `Fn(R) -> N`, where `R` is
//! the newtype's representation — the SAME type the `.value` accessor reads, off
//! the one two-shape rep law ([`crate::field_access::newtype_rep_ty`]): the
//! named-tuple for `String`, the underlying scalar leaf for `newtype Money<c> =
//! i64` — and `N` is the newtype at its bare-name default bound (`String` →
//! `String<64>`,
//! [`crate::lift::nominal_default_ty`]). The ordinary call machinery (E0701
//! arity / E0702 argument mismatch) then types the construction, so `N(r)` with
//! a wrong-typed rep argument DIAGNOSES like any other call.
//!
//! ONE generic law, no bespoke constructor: a newtype value already lowers to
//! exactly its rep's words (`plan_values_02.md` §4a), so construction is a
//! zero-instruction identity retype in the lowering pass — this module only
//! settles the TYPE. A callee whose `id` carries no rep (a record, a `data`, a
//! bare `newtype List<T, size>`) returns `None` and keeps the prior fail-soft
//! path: a type used as a value is not a constructor. So does a callee whose
//! bare name leaves a generic parameter unfilled (`Money::<USD>(150)`) — the
//! instantiation is fixed by the call site, which this synthesis does not read.

use ck_hir::{ExprId, ExprKind, Interner, ItemRef, Resolution, TypeId};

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
        ExprKind::Ref(Resolution::Item(ItemRef::Type(id))) => synth_newtype_ctor(cx, id, callee),
        ExprKind::Ref(Resolution::Variant(vid)) => {
            crate::variant_ctor::synth_variant_ctor(cx, vid, callee)
        }
        _ => None,
    }
}

/// Synthesize the constructor `Fn(R) -> N` for a newtype `id` in **callee
/// position**. `None` when `id` carries no rep at all — the caller falls back to
/// the ordinary reference synthesis (a bare type in value position ⇒ `Unknown`),
/// keeping every non-newtype type callee exactly as it was.
///
/// The **result** is the newtype at the instantiation its call-site turbofish
/// names (`String::<n>((| p, l |))`, `Money::<USD>(150)`: the turbofish is the
/// universal pin), else at its bare-name instantiation, or `Unknown` when the
/// bare name does not determine that instantiation ([`under_determined`]).
/// The **parameter** is always the rep, whichever shape it takes, so the argument
/// is checked (E0701 / E0702) even where the result is not determined.
pub(crate) fn synth_newtype_ctor(cx: &mut Walker<'_>, id: TypeId, callee: ExprId) -> Option<Ty> {
    // The rep type — the one law shared with the `v.value` read accessor, in
    // whichever of the two rep shapes this newtype declares, so a value's
    // construction argument and its rep read are the same type by construction.
    // `None` (no rep at all) short-circuits the whole fork.
    let rep = crate::field_access::newtype_rep_ty(id, cx.field_types, cx.interner)?;
    if let Some(ret) = pinned_result(cx, id, callee) {
        return Some(Ty::func(vec![rep], ret));
    }
    // The result: the newtype at its bare-name default bound, identical to what
    // a bare `N` annotation lifts to — so `let s: String = String(r)` binds with
    // no coercion (`String` and the constructor result are both `String<64>`).
    let ret = crate::lift::nominal_default_ty(id, cx.scope, cx.interner);
    let ret = if under_determined(id, &ret, cx.interner) {
        Ty::Unknown
    } else {
        ret
    };
    Some(Ty::func(vec![rep], ret))
}

/// The result a call-site turbofish names, `String::<n>` or `Money::<USD>`,
/// lifted as the same type-position spelling `String<n>` lifts (the caller's
/// binders in scope). `None` with no turbofish. A turbofish that does not fill
/// every parameter is **E0708** and the result is `Unknown`.
fn pinned_result(cx: &mut Walker<'_>, id: TypeId, callee: ExprId) -> Option<Ty> {
    let span = cx.body.expr(callee).span;
    let turbofish = crate::value_turbofish::find_variant_turbofish(cx.body_cst, span)?;
    let args_node = turbofish.children.iter().find_map(|c| match c {
        ck_syntax::SyntaxChild::Node(n) if n.kind == ck_syntax::SyntaxKind::GenericArgs => {
            Some(n.as_ref())
        }
        _ => None,
    })?;
    let args = crate::lift::lift_generic_args(
        args_node,
        id,
        cx.src,
        cx.scope,
        cx.interner,
        cx.caller_generics,
    );
    let declared = cx.interner.generic_params(id).len();
    if args.len() != declared {
        let data = cx.interner.type_data(id);
        let name = cx.interner.resolve(data.name).to_owned();
        let diag = crate::diag::e0708(&name, declared, args.len(), turbofish.span, data.span);
        cx.diagnostics.push(diag);
        return Some(Ty::Unknown);
    }
    Some(Ty::nominal(id, args))
}

/// Whether the bare newtype name leaves the constructor's result
/// **under-determined**: the declaration binds generic parameters the bare-name
/// instantiation does not fill, so the constructed value's type arguments come
/// from somewhere this synthesis cannot see. Inference here is synthesis-only by
/// design ([`crate::check::Walker::synth`] — "no expected-type pulled inward from
/// the surrounding context"), so neither the slot the value flows into nor a
/// call-site turbofish reaches this node.
///
/// `String((| p, l |))` is determined — `newtype String<size>` registers a
/// same-name arity default, so the bare name lifts to `String<64>`, exactly what
/// an annotation lifts to. `Money::<USD>(150)` is **not**: `newtype
/// Money<currency: Currency>` registers no default, so the bare name lifts to a
/// zero-argument `Money`, and naming that as the result would be a *wrong* answer
/// rather than a partial one — nominal assignability is invariant in its
/// arguments, so it would refuse the `Money<USD>` slot the value is legitimately
/// bound to (E0722 out of `impl Add<Money<USD>, …>`'s own body). The
/// under-determined result therefore stays the fail-soft `Unknown`.
///
/// **Scoped to the scalar rep shape** — the named-tuple shape keeps the bare head
/// it has always returned. That asymmetry is deliberate and measured, not an
/// oversight: `List.ck` spells its own slots bare (`fn take(c: List) -> List =
/// List((| … |))`), so a `newtype List<T, size> = (| … |)` constructor MUST keep
/// answering `List` or twelve `list_*` cells stop lowering. The two shapes are
/// structurally indistinguishable here — same unfilled parameter count, same
/// concrete rep — so nothing in the declaration separates them; only their
/// consumers' spelling does. The call-site turbofish settles it where it is
/// written ([`pinned_result`]); the un-turbofished `Temp(40)` form, which would
/// need its result checked against its slot, is what stays `Unknown`.
///
/// One rule otherwise, read off the declaration's own parameter list — no type
/// name, and no per-parameter *kind* (a tag and a size are treated alike; the
/// question is only whether the bare name fills the slot).
fn under_determined(id: TypeId, ret: &Ty, interner: &Interner) -> bool {
    if !interner.newtype_rep(id).is_empty() {
        return false;
    }
    let filled = match ret {
        Ty::Nominal { args, .. } => args.len(),
        _ => 0,
    };
    interner.generic_params(id).len() > filled
}
