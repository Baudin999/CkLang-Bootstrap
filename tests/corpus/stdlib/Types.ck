// Types.ck — the type tier's live base (slice_primitives residual copy).
//
// This is the loader-live SEED of the root `Types.ck` (repo root — the
// authored spec): ONLY the scalar aliases, landed with the primitives slice
// because the `Ty::Primitive` collapse needs `Int`/`Float`/`Size` to resolve
// as ordinary declared names. Each alias is fully TRANSPARENT (the one generic
// alias law, `ck_resolve::alloc_item`): `Int` IS `i64` — the same `TypeId`,
// the same type, everywhere.
//
// The rest of the root roster (`String<size>`, `List`, the `Error` tier, the
// world value-types) is the values slice's — it grows this file toward the
// root spec; nothing here is deleted by it.

mod Types

// ── Scalar aliases — familiar names, zero new identity (`type` is alias-only) ──
type Int   = i64
type Float = f64
type Size  = u16
