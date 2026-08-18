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
use ck_types::{FieldTypeTable, InternerLayout, PayloadTypeTable, ProjectSizeTable};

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

/// Price every **declared type application** in the closure into one
/// [`ProjectSizeTable`] — the owner's ruling that the project's tables carry
/// the sizes of the types themselves.
///
/// The enumeration is the two SHAPE tables' own rows, and deliberately not a
/// new walk: `build_field_types` and `build_payload_types` have already visited
/// every `record` field, `trait` field, `newtype` rep component and `data`
/// variant payload in the closure, and have already applied the arity defaults
/// that turn a bare `String` into `String<64>`. Re-walking the CST to find the
/// same positions would be a second enumeration to keep in step with the first;
/// reading their rows cannot drift from them.
///
/// Pricing is likewise not a second size law: every row is
/// [`ck_types::type_size`]'s own answer, memoised (see [`ProjectSizeTable`]).
///
/// Takes `&Interner`, not `&mut`: the layout adapter borrows the interner
/// immutably, so this runs as its own statement after the builders return
/// rather than inside one of them.
pub(super) fn price_declared_types(
    interner: &Interner,
    field_types: &FieldTypeTable,
    payload_types: &PayloadTypeTable,
) -> ProjectSizeTable {
    let layout = InternerLayout::new(interner, field_types, payload_types, list_type_id(interner));
    let mut table = ProjectSizeTable::new();
    for ty in field_types
        .declared_types()
        .chain(payload_types.declared_types())
    {
        table.price(ty, &layout);
    }
    table
}
