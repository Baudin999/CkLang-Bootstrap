// Types.ck — the type tier's live base (grows toward the root `Types.ck` spec).
//
// This is the loader-live SEED of the root `Types.ck` (repo root — the authored
// spec). Landed incrementally: the primitives slice added the scalar aliases (the
// `Ty::Primitive` collapse needs `Int`/`Float`/`Size` to resolve as ordinary
// declared names); the values slice (V4) adds the base value-type roster —
// `String`/`EmptyString`/`List`/`Map`/`Set` — so the `Ty::String`/`Ty::EmptyString`
// variant collapse has real declared names to resolve against.
//
// Each alias is fully TRANSPARENT (the one generic alias law,
// `ck_resolve::alloc_item`): `Int` IS `i64` — the same `TypeId`, the same type,
// everywhere. `usize` is a Floor scalar alias (Floor.ckh), in scope unqualified
// here via the well-known-scalar registry, so the `String` rep resolves.
//
// OWNED DIVERGENCE (values V4): the `composes` clauses of the authored root spec
// (`Sized`/`Collection`/`Equals`/`Ord`/`Show`/`Concat`) are TRIMMED here until the
// traits slice lands those trait declarations — the Floor.ck precedent (a declared
// surface trimmed to what the current slice can honestly resolve; an unknown
// composed trait is silent today, tracked-debt #14, so trimming avoids faking a
// trait body to go green). The reps and the bounds are real; only the
// trait-composition surface waits. The rest of the root roster (the `Error` tier,
// the world value-types + their literal pipeline) is a later slice's; nothing here
// is deleted by it.

mod Types

// ── Scalar aliases — familiar names, zero new identity (`type` is alias-only) ──
type Int   = i64
type Float = f64
type Size  = u16                     // the type-level bound on every collection

// ── Base value types — `String`/`List`/`Map`/`Set` are `newtype`s, not built-ins ──
// `String` is STRUCTURALLY NON-EMPTY; the empty case is its own type `EmptyString`.
// The rep is SPELLED, not compiler-known-by-name (nothing is special): a `String`
// value is the two-word descriptor `(| position, len |)` — `position` a byte offset
// into the actor region, `len` the live byte count. `size` is the type-level
// CAPACITY bound (`len ≤ size`). It lowers by the SAME generic value-type law as
// every POD `newtype`; there is no `resolve == "String"` arm.
newtype String<size: Size> = (| position: usize, len: usize |)
type    String = String<64>          // bare `String` ≡ `String<64>` — LOCKED same-name
                                     // alias (owner, 2026-07-11): the name resolves BY
                                     // ARITY — bare `String` → this default `String<64>`,
                                     // `String<N>` → the parameterized newtype.
record  EmptyString {}               // the single inhabitant, `""`

// The homogeneous, bounded sequence; the bounded key→value map; the bounded set.
newtype List<T, size: Size>
newtype Map<K, V, size: Size>
newtype Set<T, size: Size>
