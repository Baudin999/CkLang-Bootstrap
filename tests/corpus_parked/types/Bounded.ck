// Bounded — the bounded-collection contract.
//
// Every collection type in CkLang carries its maximum size at the type
// level (docs/types.md · "Collections carry a maximum size"). A bare
// `List<T>` is accepted only as a parameter, where the caller's argument
// supplies the bound; a bare field or `let` has no caller and is refused
// (docs/05-control.md, DESIGNED). The mechanism that enforces this — the Q4
// lock in temp.md (2026-05-29) — is the **named lowercase trait
// parameter**: a lowercase parameter is both a type-identity slot and a
// value-level field on every implementing value.
//
// This file exhibits the contract layer (`Sized`, `Collection`) and three
// stdlib `newtype` implementations (`List`, `Map`, `RingBuffer`). The
// composition rule (Q4): `composes` mixes in **traits only** — newtypes
// never compose other newtypes. That keeps the trait/newtype line crisp
// and stops `composes` sliding into class inheritance.
//
// docs/traits.md · "Trait fields" is the body-field form; the parameter
// form here EXTENDS that — a lowercase parameter contributes both a field
// AND type identity. Body fields are runtime-only; parameter fields are
// pinned at the type level. Different jobs, no overlap.

mod Bounded

// `Size = u16`. The type every size bound is written in (`String<256>`,
// `List<Int, 12>`, `Buffer<T, size>`). Locked 2026-06-03: `u16` caps a bound
// at 65535 — wide enough for `String<256>` and the language's intended
// collection sizes, and still a compact two-byte type-level slot. (A `u8`
// capped at 255 and could not hold the `<256>` bounds the stdlib already
// uses; `usize` would bloat the type-level slot to eight bytes to save a
// couple of explicit widening casts at arithmetic sites — `Size` is a
// type-level identity, so compactness wins and the sites widen explicitly.)
type Size = u16

// `Sized<size: Size>` — the base contract: "this type carries a max size."
// `size` is lowercase, so:
//   1. It is a type-level parameter — `Sized<12>` ≠ `Sized<13>`.
//   2. It contributes a field of the same name to every implementing value.
//
// `fn size_of(c: T) -> Size` is redundant with the field — it returns
// `c.size` by construction — but it gives generic code that constrains on
// `Sized<_, _>` a method to call without naming the field directly.
// (Whether this method is needed at all is open; the parameter-as-field
// rule already provides `c.size`.) The receiver `c` is typed by the
// trait's `T` parameter — there is no privileged `Self`, so the
// implementing type is named explicitly like every other generic.
trait Sized<T, size: Size> {
  fn size_of(c: T) -> Size
}

// `Collection<T, size: Size>` composes Sized<T, size> — every Collection IS
// Sized. `len(c)` is the runtime length, bounded above by `size` (the
// type-level capacity). The "len ≤ size" relation is a contract; whether
// the type system enforces it via refinements or only via runtime invariant
// is open.
trait Collection<T, size: Size> composes Sized<T, size> {
  fn len(c: T) -> usize
}

// --- stdlib newtypes -----------------------------------------------------
//
// These are TYPES with backing representations — opaque to the user,
// implementing the Collection contract. `newtype` is the right keyword
// because the body is opaque (the buffer layout is the runtime's concern);
// `record` would expose internal fields, and `trait` would be a contract,
// not an implementation.
//
// Each composes its trait contracts (Equals, Ord, Show) the way `record Point
// composes Show, Equals, Hash` does today (docs/records.md · "Trait
// participation"). Auto-derive rules apply (docs/traits.md · "Auto-derive
// rules").

newtype List<T, size: Size>      composes Collection<T, size>, Equals, Ord, Show
newtype Map<K, V, size: Size>    composes Collection<V, size>, Equals, Show
newtype RingBuffer<T, size: Size> composes Collection<T, size>

// --- A user-defined collection-like type ---------------------------------
//
// User code uses `record` (transparent) or `newtype` (opaque) and composes
// the Collection trait. It does NOT compose `List` — that would be one
// newtype composing another, which the Q4 lock forbids (no class
// inheritance). Composing the trait gives the discipline uniformly.
//
// `Tape<T, size>` is a fixed-size tape: a List under the hood with a
// distinct identity, so traits that operate on `Tape<T, size>`
// specifically (a `impl Show<Tape<u8, 64>>`) don't apply to `List<u8, 64>`.
record Tape<T, size: Size> composes Collection<T, size> {
  // The fields here would be the tape's working state — a backing list, a
  // cursor. They are part of the record's shape and visible via the
  // record's accessors (docs/records.md · "Access"); they do NOT shadow
  // the `size` field contributed by Collection.
  cursor: usize,
}

// --- Reading the parameter field uniformly -------------------------------
//
// Every value of a type that composes `Sized<size>` carries `value.size`,
// no matter how it was constructed. That's not a special method on
// Collection — it falls out of the parameter-as-field rule (temp.md ·
// "Named lowercase parameters").
fn capacity<T>(c: T) -> Size where T is Sized<_, _> {
  c.size
}

fn used<T>(c: T) -> usize where T is Collection<_, _> {
  c.len()
}
