// Types.ck — the type tier this compiler delivers: the aliases it resolves, the
// `Sized`/`Collection` spine, and `String` and `List` by name and the traits they
// compose. Each declaration is copied from tests/stdlib_parked/Types.ck, the old
// stdlib, which keeps the rest. `String` and `List` leave out the
// `(| position: usize, len: usize |)` descriptor written there: this compiler
// stores a list inline, its length and then its elements, and the layout layer
// says how.

mod Types

// ── Scalar aliases — familiar names, zero new identity (`type` is alias-only) ──
type Int   = i64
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
   fn len(c: T) -> Int                 // the live count, always ≤ size
}

// Each composes the behaviour traits it supports. The behaviour traits (`Equals`/
// `Ord`/`Show`/`Concat`) live in `Prelude.ck` (`mod Prelude`) and bind
// UNQUALIFIED — the composes probe is the compilation-global trait roster, not
// per-module scope (pinned 2026-08-15:
// composes_resolves_a_prelude_trait_unqualified,
// an_unknown_composes_trait_name_refuses). Authored toward the root spec;
// nothing here fakes a row.
newtype String<size: Size> composes Sized<String, size>, Equals, Ord, Show, Concat
type    String = String<64>          // bare `String` ≡ `String<64>` — LOCKED same-name
                                     // alias (owner, 2026-07-11): the name resolves BY
                                     // ARITY — bare `String` → this default `String<64>`,
                                     // `String<N>` → the parameterized newtype.

// The homogeneous, bounded sequence.
newtype List<T, size: Size> composes Collection<T, size>, Equals, Ord, Show, Concat

// The optional value: `Some<T>` holds one value, the record `Some<T> { value: T }`,
// and `None` holds none. Each instantiation is its own type, `Option<Int>` is not
// `Option<String<5>>`, and a variant is reached through it, as in `Option<Int>::None`.
data Option<T> { | Some<T> | None }
