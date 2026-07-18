//! CkLang's [`assignable`] relation — the whole of the language's "subtyping":
//! four cases over the nominal/union/`Nothing` core, plus one **structural**
//! rule for the compiler-known `Tuple` product (component-wise). There is no
//! lattice, no variance, and no *width* subtyping — a tuple's arity is fixed
//! and its components are matched positionally; the only depth is into a
//! tuple's own components.

use crate::Ty;

/// May a value of type `from` be used where `to` is expected?
///
/// This is the *whole* of CkLang's assignability — there is no general
/// subtyping. It is the disjunction of exactly four cases
/// (`docs/impl/type-system/type-representation.md`):
///
/// 1. **Identity** — `from` and `to` are the same `Ty` (same nominal `TypeId`
///    with **identical** type arguments; invariant).
/// 2. **Tag membership into a union** — `to` is a union and `from` is a member,
///    or a sub-union all of whose members are members of `to`.
/// 3. **`Nothing` into anything** — a value that can never exist is vacuously
///    usable anywhere.
/// 4. **The `String` / `EmptyString` split** — case 2 specialized to the
///    built-in text union `String or EmptyString`; it needs no extra code,
///    since `String` and `EmptyString` are ordinary members of that union.
///
/// 5. **Structural tuples** — two tuples (either spelling of §2a: the unnamed
///    [`Ty::Tuple`] or the named [`Ty::NamedTuple`], and either *bridged* to the
///    other) are assignable when they have the **same arity** and each component
///    type is assignable component-wise, positional. This is the one structural
///    rule; identity (case 1) already covers the invariant-equal case (labels
///    included), so this adds only the per-component `Nothing` / union-membership
///    flow — and the positional-literal-into-named-slot bridge (`Alloc.ck`).
///
/// Everything outside these is **not** assignable (a future `E07xx`): no width
/// subtyping, no variance, no numeric coercion.
#[must_use]
pub fn assignable(from: &Ty, to: &Ty) -> bool {
    // TY2 fail-soft short-circuit: an `Unknown` on either side suppresses the
    // cascade. The upstream pass already reported the real error; the checker
    // would otherwise emit a second, derived diagnostic with no extra signal.
    // This is the **implementation's** short-circuit, not a fifth semantic
    // case — see the keystone in `docs/impl/type-system/type-representation.md`.
    if matches!(from, Ty::Unknown) || matches!(to, Ty::Unknown) {
        return true;
    }
    // Case 1: identity (type arguments must match exactly — invariance).
    if from == to {
        return true;
    }
    // Case 3: `Nothing` flows into anything.
    if matches!(from, Ty::Nothing) {
        return true;
    }
    // Case 5: structural tuple assignability — same arity, each component
    // assignable (component-wise, positional). The one structural rule; case 1
    // already handled the invariant-equal case. It spans BOTH tuple spellings of
    // `plan_values_02.md` §2a — the unnamed `Ty::Tuple` and the named
    // `Ty::NamedTuple` — and bridges them: "a tuple literal is positional and
    // types against either spelling of the slot", so a positional literal
    // (`Ty::Tuple`) flows into a named return slot (`Ty::NamedTuple`, the
    // `Alloc.ck` shape) and vice-versa. The match is by component *type*,
    // position-for-position; labels never gate assignability (identity, case 1,
    // is where labels are load-bearing).
    if let (Some(from_c), Some(to_c)) = (tuple_component_tys(from), tuple_component_tys(to)) {
        return from_c.len() == to_c.len()
            && from_c.iter().zip(to_c).all(|(f, t)| assignable(f, t));
    }
    // Cases 2 & 4: tag (or sub-union) membership into a union. Members are
    // normalized leaves, so set membership is plain equality.
    if let Ty::Union(members) = to {
        return match from {
            Ty::Union(from_members) => from_members.iter().all(|m| members.contains(m)),
            single => members.contains(single),
        };
    }
    false
}

/// The ordered **component types** of either tuple spelling — the positional
/// `Ty::Tuple` (component types verbatim) or the named `Ty::NamedTuple` (the
/// type half of each label→type pair, labels dropped). `None` for a non-tuple.
/// Lets the one structural rule in [`assignable`] bridge the two spellings
/// component-wise without four near-identical arms.
fn tuple_component_tys(ty: &Ty) -> Option<Vec<&Ty>> {
    match ty {
        Ty::Tuple(components) => Some(components.iter().collect()),
        Ty::NamedTuple(components) => Some(components.iter().map(|(_, c)| c).collect()),
        _ => None,
    }
}
