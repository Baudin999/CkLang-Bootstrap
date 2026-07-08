//! The [`ExistentialKind`] — the closed set of existential types the language
//! admits (exactly one today: the built-in `Error`).

/// The discriminant of a [`Ty::Existential`](crate::Ty::Existential) — the
/// closed, non-extensible set of existential types the language admits. There
/// is exactly one today, the built-in [`Error`](ExistentialKind::Error); the
/// enum is named (rather than `Ty` carrying a bare `Error` case) so the future
/// meta-substrate payload existentials (`MetaEvent` / `TaggedValue`) slot in
/// without reshaping `Ty` (`docs/impl/type-system/TY8-or-surface-and-panic-payloads.md`
/// — "Existential variant's place in the IR", locked 2026-05-28).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ExistentialKind {
    /// The built-in `Error` existential — "some value implementing `Error`".
    /// Bound by `trap(e: _)` / `trap(e: Error)`, the type of a `cause` field
    /// and a three-arg `Panic::raise`'s `cause`. Opaque under
    /// [`assignable`](crate::assignable) (identity only); its concrete type is
    /// recovered by an exhaustive `match` whose open tag set forces a `_` arm.
    Error,
}
