//! The [`TypeVarId`] — a generic type parameter awaiting instantiation.

/// A generic type parameter awaiting instantiation — the `T` in `List<T>`
/// before it is pinned to a concrete type. Allocated by the checker (not the
/// resolver), local to one generic scope; the inner `u32` is its dense index.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TypeVarId(pub u32);
