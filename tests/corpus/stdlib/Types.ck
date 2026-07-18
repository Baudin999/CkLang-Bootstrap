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

// ═══════════════════════════════════════════════════════════════════════════
//  The bound spine — every collection carries its maximum size at the type level
//  (docs/types.md "Collections carry a maximum size"). `Sized` pins the bound as
//  both a type-identity slot and a readable field; `Collection` adds the length.
//  (traits T-2: the traits tier lands ahead of the world value-types, which are a
//  later slice's — plan.md slice 8.)
// ═══════════════════════════════════════════════════════════════════════════

trait Sized<T, size: Size> {
   fn size_of(c: T) -> Size            // = size, by construction (the named param)
}

trait Collection<T, size: Size> composes Sized<T, size> {
   fn len(c: T) -> usize               // the live count, always ≤ size
}

// ── Base value types — `String`/`List`/`Map`/`Set` are `newtype`s, not built-ins ──
// `String` is STRUCTURALLY NON-EMPTY; the empty case is its own type `EmptyString`.
// The rep is SPELLED, not compiler-known-by-name (nothing is special): a `String`
// value is the two-word descriptor `(| position, len |)` — `position` a byte offset
// into the actor region, `len` the live byte count. `size` is the type-level
// CAPACITY bound (`len ≤ size`). It lowers by the SAME generic value-type law as
// every POD `newtype`; there is no `resolve == "String"` arm.
//
// Each composes the behaviour traits it supports. The behaviour traits (`Equals`/
// `Ord`/`Show`/`Concat`) live in `Prelude.ck` (`mod Prelude`), so an unqualified
// `composes Equals` here does not yet resolve — the clause is SILENT (debt #14, the
// same fail-soft the trimmed roster already relied on), a no-op until the operators
// slice injects the root traits into unqualified scope. Authored toward the root
// spec; nothing here fakes a row.
newtype String<size: Size> = (| position: usize, len: usize |) composes Sized<String, size>, Equals, Ord, Show, Concat
type    String = String<64>          // bare `String` ≡ `String<64>` — LOCKED same-name
                                     // alias (owner, 2026-07-11): the name resolves BY
                                     // ARITY — bare `String` → this default `String<64>`,
                                     // `String<N>` → the parameterized newtype.
record  EmptyString {}               // the single inhabitant, `""`

// The homogeneous, bounded sequence; the bounded key→value map; the bounded set.
newtype List<T, size: Size>   composes Collection<T, size>, Equals, Ord, Show, Concat
newtype Map<K, V, size: Size> composes Collection<V, size>, Equals, Show
newtype Set<T, size: Size>    composes Collection<T, size>, Equals, Show

// ═══════════════════════════════════════════════════════════════════════════
//  Base `data` — the one nullable. There is NO `Result`/`Either`/`Err<T>` wrapper
//  (errors are data, returned in an `or`-union); `Option` is the ordinary "maybe a
//  value", never an error envelope (docs/types.md "Generics").
// ═══════════════════════════════════════════════════════════════════════════

data Option<T> {
   None,
   Some(T),
}

// ═══════════════════════════════════════════════════════════════════════════
//  The Error tier — an error is DATA, never a wrapper. `Error` is a TRAIT that
//  CONTRIBUTES four fields (mixin): a concrete error is `data X composes Error {…}`.
//  The author supplies `hint`; the compiler/runtime supply the rest.
// ═══════════════════════════════════════════════════════════════════════════

trait Error {
   hint:       String                 // required — the non-empty trailing arg at construction
   site:       SourceLoc              // provided — compiler-injected file:line:col
   stacktrace: List<Frame, 64>        // provided — runtime snapshot AT CREATION (bound: 64 frames)
   cause:      Error or NoCause       // provided — the in-scope handled error, else NoCause
}

record NoCause {}                                        // zero-field sentinel for `cause`
record Frame      { fn_name: String, site: SourceLoc }   // one element of a stacktrace
record SourceLoc  { file: String, line: u32, col: u32 }  // compiler-injected creation site

record AssertViolation composes Error {}                 // raised on a failed predicate

record OutOfMemory   composes Error {}
record Unreachable   composes Error {}
record HardwareFault composes Error {}
