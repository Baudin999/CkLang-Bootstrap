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
/// 5. **Structural tuples** — two [`Ty::Tuple`]s are assignable when they have
///    the **same arity** and each component is assignable (component-wise,
///    positional). This is the one structural rule; identity (case 1) already
///    covers the invariant-equal case, so this adds only the per-component
///    `Nothing` / union-membership flow that cases 2–4 grant at the top level.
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
    // already handled the invariant-equal case.
    if let (Ty::Tuple(from_c), Ty::Tuple(to_c)) = (from, to) {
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
