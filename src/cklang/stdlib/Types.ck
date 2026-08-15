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
// The values-V4 OWNED DIVERGENCE (composes clauses trimmed until the traits
// slice landed) is CLOSED: the clauses below spell the authored root spec in
// full — the `Sized`/`Collection` spine plus the behaviour traits. What made
// them look unspellable was an ATTRIBUTION boundary, never resolution (probed
// 2026-08-15): when this stdlib rides as a dependency, its own diagnostics are
// dropped at the app boundary (`ck_driver/src/load.rs` — each unit reconciles
// against its own trap.md), so no app check ever vouched for these lines. The
// machine that reads them is the SELF-ROOT check (`app == stdlib`), gated by
// `ck_driver/tests/stdlib_composes_silence.rs`. The reps and the bounds are
// real. The rest of the root roster (the `Error` tier, the world value-types +
// their literal pipeline) is a later slice's; nothing here is deleted by it.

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
// Each composes the behaviour traits it supports, exactly as the root spec
// authors them. The traits (`Equals`/`Ord`/`Show`/`Concat`) live in
// `Prelude.ck` (`mod Prelude`) and bind UNQUALIFIED: the composes probe is the
// compilation-global trait roster, not per-module scope (pinned:
// composes_resolves_a_prelude_trait_unqualified,
// composes_resolves_a_sibling_module_trait; an unknown name refuses with E0753
// — an_unknown_composes_trait_name_refuses). A qualified `Prelude::Equals` is
// not a spelling at all: the clause grammar takes bare identifiers only, and
// the parser reports the `::` as E0013 "unexpected token at top level"
// (a_qualified_composes_trait_name_is_a_grammar_gap). The caveat is pinned,
// not silent: an app check drops this page's diagnostics at the attribution
// boundary, so it is the SELF-ROOT check — gated in
// `ck_driver/tests/stdlib_composes_silence.rs` — that vouches for this line.
// Nothing here fakes a row.
newtype String<size: Size> = (| position: usize, len: usize |) composes Sized<String, size>, Equals, Ord, Show, Concat
type    String = String<64>          // bare `String` ≡ `String<64>` — LOCKED same-name
                                     // alias (owner, 2026-07-11): the name resolves BY
                                     // ARITY — bare `String` → this default `String<64>`,
                                     // `String<N>` → the parameterized newtype.
// `EmptyString` is the SAME descriptor, spelled again — a `(| position, len |)`
// pair whose `len` is statically 0. It is not a fieldless `record`: a `""` value
// lowers to the same two-word string constant every other literal does, so a
// zero-word shape was a fiction the size path had to paper over with a
// String-reads-EmptyString's-width carve-out. Spelling the representation here
// retires that carve-out — the width comes off this line, by the one
// declaration-read law, exactly as `String`'s and `List`'s do.
newtype EmptyString = (| position: usize, len: usize |)   // the single inhabitant, `""`

// The homogeneous, bounded sequence; the bounded key→value map; the bounded set.
// L0 — `List` carries the SAME two-word descriptor `String` does, one line
// above: `(| position, len |)`, a bounded immutable POD. This line is not
// documentation of a shape the compiler knows elsewhere; it IS the shape. Both
// declarations are read by one resolver into one row, so a list value and a
// string value are two words for the same reason, and neither type is named
// anywhere in the decision.
//
// Before it, `List` spelled no representation at all and the compiler fell back
// to a bare buffer-pointer word — which is why `len` had nothing to return, why
// an index past the written length read a slot nobody wrote, and why
// `[v, ..rest]` could not be built (a spread must copy `rest`'s elements and
// there was no count to copy). Three symptoms of one absent word.
//
// Nothing about a list is special: it is a value type, so it lowers by the same
// generic law as `String`, `Color`, `Money` and every other POD `newtype`. The
// element type `T` and the bound `size` are compile-time only — they fix the
// STRIDE and the reservation, never the two words a list value occupies.
newtype List<T, size: Size> = (| position: usize, len: usize |) composes Collection<T, size>, Equals, Ord, Show, Concat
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
//  CONTRIBUTES three fields (mixin): a concrete error is `data X composes Error {…}`.
//  The author supplies `hint`; the compiler/runtime supply the rest.
//
//  A LOCATION IS A SPAN (ruling #46 (3), plan_call_stack §2.3). `SourceLoc` is
//  `(file, start, end)` — the same triple the raise cell and the meta wire
//  already carry — and never a file NAME, a line or a column: the reader holds
//  the source and derives all three. No strings in the binary; a name table is
//  bytes in every shipped binary serving a path that must never run.
//
//  THE TRACE IS NOT A FIELD HERE. `stacktrace: List<Frame, 64>` was deleted in
//  the same ruling: a fixed stdlib page cannot spell a PER-PROGRAM derived
//  bound, so its `64` was a magic capacity (CLAUDE.md §1 rule 3) — it proved
//  nothing and moved the crash. The trail lives in the raise cell, as a Ring
//  whose capacity IS the program's maximum call depth in frames, computed once
//  by the compiler (`ck_lower::raise_cell`). `Frame` stays: it is the shape of
//  one block of that Ring, and the shape the report reads back.
// ═══════════════════════════════════════════════════════════════════════════

trait Error {
   hint:       String                 // required — the non-empty trailing arg at construction
   site:       SourceLoc              // provided — compiler-injected raise-site span
   cause:      Error or NoCause       // provided — the in-scope handled error, else NoCause
}

record NoCause {}                                            // zero-field sentinel for `cause`
record Frame      { fn_site: SourceLoc, call_site: SourceLoc } // one block of the crash trail
record SourceLoc  { file: u32, start: u32, end: u32 }          // a SPAN, resolved by the reader

record AssertViolation composes Error {}                 // raised on a failed predicate

record OutOfMemory   composes Error {}
record Unreachable   composes Error {}
record HardwareFault composes Error {}

// EXCISED (owner ruling, 2026-08-15): the world-type tier that stood here
// (Literal claims, Color/Money/Geo/Date/Time and their fold helpers and
// Show formats) is not imported into this tree — its engines acquired
// regions at run time, and the self-hosted compiler does not need it.
