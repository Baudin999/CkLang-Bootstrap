// Types.ck — the type tier this compiler delivers: the aliases it resolves, the
// `Collection` spine, and `String` and `List` by name. A type gets each trait it
// has through an `impl` in Prelude.ck, never by naming it here. The aliases,
// `List`, `Option` and `Decimal` are copied from tests/stdlib_parked/Types.ck,
// the old stdlib, which keeps the rest. `List` leaves out the descriptor
// `(| position: usize, len: usize |)` written there: this compiler stores a
// list inline, one occupancy bit per slot and then its slots, and the layout
// layer says how. Two depart from the old stdlib, for the list model:
// `Collection` declares `len` as the slots, `pos` and `clear`, which takes a slot or none, and requires no
// `Sized`, since `len()` is the one name of the slots; and `String` is an alias
// of `List<byte, size: size>`, no newtype, since a string is a list of bytes and no
// type of its own.

mod Types

// ── Scalar aliases — familiar names, zero new identity (`type` is alias-only) ──
type Int   = i64
type Size  = u16                     // the type-level bound on every collection

// ═══════════════════════════════════════════════════════════════════════════
//  The bound spine — every collection carries its size at the type level, and
//  holds all its slots from the start, each filled or empty by its occupancy bit.
// ═══════════════════════════════════════════════════════════════════════════

trait Collection<T> {
   size: Size                          // its slots, which each impl fixes: `C<size: n>` reads it of any collection C
   fn len(c: T) -> Int                 // its slots, `size`, known at compile time
   fn pos(c: T) -> Int                 // its first empty slot, where an append writes; `size` when full
   fn clear(mut c: T) -> Unit          // every slot emptied where it lies: `xs.clear();`
   fn clear(mut c: T, slot: Int) -> Unit // slot `slot` emptied alone where it lies: `xs.clear(i);`
}

// A string is a list of bytes, not a type of its own: `String<size: 5>` is
// `List<byte, size: 5>`, and a type match cannot tell them apart.
type String<size: Size> = List<byte, size: size>
type String = String<size: 64>          // bare `String` ≡ `String<size: 64>` — LOCKED same-name
                                        // alias (owner, 2026-07-11): the name resolves BY
                                        // ARITY — bare `String` → this default `String<64>`,
                                        // `String<N>` → the alias at N.

// The homogeneous, bounded sequence. Its traits are its impls in Prelude.ck:
// `Collection`, whose methods are the compiler's Floor leaves of every list,
// `Equals` where its element has `Equals`, `Append`, and `Show` for a list of bytes.
newtype List<T, size: Size>

// The optional value, which a read of a list slot answers: `Some<T>` holds one value,
// the record `Some<T> { value: T }`, and `None` holds none. Each instantiation is its own
// type, and a variant is reached through it, as in `Option<Int>::None`.
data Option<T> { | Some<T> | None }

// An error is a type with an impl of `Error`, which asks for one thing: its hint, the text
// a person reads about what went wrong. A function answers a functional error in a union,
// `T or E`, which its caller matches.
trait Error<E> {
   fn hint(e: E) -> String
}

// What `T::checked(e)` answers when a claim of its arithmetic fails, the error side of
// `T or IntegerBound`: an answer past its type, a shift's amount outside the width, or a
// divisor of 0. Copied from tests/stdlib_parked/Bounds.ck, which writes `composes Error`
// after it; it is an error through its `impl Error` in Prelude.ck.
data IntegerBound { | Overflow | ShiftPastWidth | DivideByZero }

// What `xs.append(ys)` answers when the filled items of ys do not all fit the free slots
// of xs: the free slots xs has, and the items the append needed. It is an error through its
// `impl Error` in Prelude.ck.
record CollectionFull { free: Int, needed: Int }

// CkLang's own fractional number: exact, a count of units of 10^-places in one i64,
// so a `Decimal<2>` holds 12.34 as 1234. Each number of places is a type of its own.
// Its operators are the i64's, by impls in Prelude.ck over the i64 inside, and it
// derives the i64's `-x` and `%`, which read its units as they are; a fractional
// literal is a Decimal with as many places as it writes digits after its point.
newtype Decimal<places: Size> = i64 derive(Neg, Rem)
