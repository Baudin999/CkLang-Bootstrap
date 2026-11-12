// Types.ck — the type tier this compiler delivers: the aliases it resolves, the
// `Collection` spine, and `String` and `List` by name and the traits they
// compose. The aliases, `List`, `Option` and `Decimal` are copied from
// tests/stdlib_parked/Types.ck, the old stdlib, which keeps the rest. `List`
// leaves out the `(| position: usize, len: usize |)` descriptor written there:
// this compiler stores a list inline, one occupancy bit per slot and then its
// slots, and the layout layer says how. Two depart from the old stdlib, for the
// list model: `Collection` declares `len` as the slots, `pos` and `clear`, and
// composes no `Sized`, since `len()` is the one name of the slots; and `String`
// is an alias of `List<byte, size>`, no newtype, since a string is a list of
// bytes and no type of its own.

mod Types

// ── Scalar aliases — familiar names, zero new identity (`type` is alias-only) ──
type Int   = i64
type Size  = u16                     // the type-level bound on every collection

// ═══════════════════════════════════════════════════════════════════════════
//  The bound spine — every collection carries its size at the type level, and
//  holds all its slots from the start, each filled or empty by its occupancy bit.
// ═══════════════════════════════════════════════════════════════════════════

trait Collection<T, size: Size> {
   fn len(c: T) -> Int                 // its slots, `size`, known at compile time
   fn pos(c: T) -> Int                 // its first empty slot, where an append writes; `size` when full
   fn clear(c: T) -> T                 // every slot emptied; `c.clear(i)` empties slot i alone. Written
                                       // `mut xs with xs.clear();`, or `xs.clear();` in a region
}

// Each composes the behaviour traits it supports. The behaviour traits (`Equals`/
// `Ord`/`Show`/`Concat`) live in `Prelude.ck` (`mod Prelude`) and bind
// UNQUALIFIED — the composes probe is the compilation-global trait roster, not
// per-module scope (pinned 2026-08-15:
// composes_resolves_a_prelude_trait_unqualified,
// an_unknown_composes_trait_name_refuses). Authored toward the root spec;
// nothing here fakes a row.

// A string is a list of bytes, not a type of its own: `String<5>` is
// `List<byte, 5>`, and a type match cannot tell them apart.
type String<size: Size> = List<byte, size>
type String = String<64>                // bare `String` ≡ `String<64>` — LOCKED same-name
                                        // alias (owner, 2026-07-11): the name resolves BY
                                        // ARITY — bare `String` → this default `String<64>`,
                                        // `String<N>` → the alias at N.

// The homogeneous, bounded sequence.
newtype List<T, size: Size> composes Collection<T, size>, Equals, Ord, Show, Concat

// The optional value, which a read of a list slot answers: `Some<T>` holds one value,
// the record `Some<T> { value: T }`, and `None` holds none. Each instantiation is its own
// type, and a variant is reached through it, as in `Option<Int>::None`.
data Option<T> { | Some<T> | None }

// What `T::checked(e)` answers when a claim of its arithmetic fails, the error side of
// `T or IntegerBound`: an answer past its type, a shift's amount outside the width, or a
// divisor of 0. Copied from tests/stdlib_parked/Bounds.ck without its `composes Error`:
// this compiler does not deliver `composes` on a data type yet.
data IntegerBound { | Overflow | ShiftPastWidth | DivideByZero }

// CkLang's own fractional number: exact, a count of units of 10^-places in one i64,
// so a `Decimal<2>` holds 12.34 as 1234. Each number of places is a type of its own.
// Its operators are the i64's, by impls in Prelude.ck over the i64 inside; a
// fractional literal is a Decimal with as many places as it writes digits after its
// point.
newtype Decimal<places: Size> = i64
