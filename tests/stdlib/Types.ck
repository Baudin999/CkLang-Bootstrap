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
//  The bound spine — every collection carries its maximum size at the type level.
//  `Sized` pins the bound as both a type-identity slot and a readable field;
//  `Collection` adds the length.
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

// CkLang's own fractional number: exact, a count of units of 10^-places in one i64,
// so a `Decimal<2>` holds 12.34 as 1234. Each number of places is a type of its own.
// Its operators are the i64's, by impls in Prelude.ck over the i64 inside; a
// fractional literal is a Decimal with as many places as it writes digits after its
// point.
newtype Decimal<places: Size> = i64
