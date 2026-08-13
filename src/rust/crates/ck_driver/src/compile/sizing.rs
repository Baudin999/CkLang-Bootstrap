//! The inputs the driver's **size queries** share.
//!
//! Three queries fold `ck_types`'s one sizing law over a closure — the
//! per-actor arena size ([`super::mem`], the `--mem` report), the
//! recursion-aware call-stack size ([`super::recursion`]), and the whole-app
//! report ([`super::sizes`], `ckc sizes`). Each builds its own
//! [`ck_types::InternerLayout`], and each needs the same one nominal fact to
//! build it: which [`TypeId`] is the built-in `List`.
//!
//! It lives here because it is a *law*, not a lookup, and three copies of a law
//! is three chances to get it differently wrong — which is exactly what
//! happened: two of the three resolved `List` on the per-module scope, where it
//! is not, so every `List` field they sized came back opaque.

use ck_hir::{Interner, TypeId};

/// The built-in `List`'s [`TypeId`], resolved the way `ck_types::lift` resolves
/// any cross-unit type reference: the **project-global nominal roster**
/// (`lift_scope_head`'s fallback). `None` in a closure that declares no `List`
/// at all.
///
/// **Not** `scope.lookup`. `List` is declared once, in the stdlib's `Types`, and
/// an app module imports nothing — the corpus has no import statement anywhere,
/// because a cross-unit type reference binds through the project-global roster
/// instead. So a per-module scope lookup for `List` always misses, and a layout
/// built from that miss reports every bounded `List<T, N>` field as `Opaque`
/// rather than `handle + N × stride` — a silently wrong number in a tool whose
/// whole value is the number.
/// Reads the **canonical well-known id** rather than re-deriving one from the
/// name (values-determinism): `Interner::list_id()` is the id resolve bound when
/// it collected `newtype List<T, size>`, the same one `list_literal_nominal` and
/// the lowering pass read. Going through the roster by name worked, but left two
/// name-keyed paths to `List` where one id-keyed path will do — and it was the
/// existence of a second path that let `list_literal_nominal` diverge onto a
/// per-module `scope.lookup` unnoticed.
pub(super) fn list_type_id(interner: &Interner) -> Option<TypeId> {
    interner.list_id()
}
