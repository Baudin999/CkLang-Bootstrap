// Bounds — impl: the loop-bound floor (MA1.2). Public surface + prose in
// Bounds.ckh. Ordinary CkLang — nothing native: `exceeded` is a REAL LC10
// `Panic::raise`, exactly the `Arena::alloc` OOM shape.
//
// `while<N>` ENFORCES its declared bound at runtime: the loop lowering
// (ck_lower's CFG desugaring) counts iterations in a synthetic local and
// calls `exceeded` when the count passes `N` while the condition still
// holds — the bounded-everything family's uniform rule (`rec<N>` →
// StackOverflow, the arena → OutOfMemory::Exhausted). A declared bound that
// was not enforced would let `while<8> true { }` spin — the exact CPU burn
// decisions-scheduler-model.md bans (indefinite execution is a scheduled
// actor, never a loop).

mod Bounds

trait Error { hint: String }

data IterationBound composes Error {
  Exceeded
}

// The bound-exceeded raise: called by the compiler-lowered `while<N>` guard
// when iteration N+1 would begin. Untrapped, it crashes the actor with the
// LC10 report — a VALID outcome the supervisor observes.
fn exceeded() -> Unit effect Panic {
  Panic::raise(IterationBound::Exceeded, "the loop's declared iteration bound `while<N>` was exceeded; raise the bound, or restructure indefinite work as a scheduled actor")
}

// The list-length floor (owner ruling, 2026-09-29). A list has a capacity
// (`size`, in its type) and a length (`len`, how many slots were written).
// `xs[i]` reads only below `len`: a slot nobody wrote holds no value, and a 0
// read out of it would be indistinguishable from a 0 someone stored. `xs[i]
// with mut v` writes only at or below `len`: below overwrites, at appends and
// grows `len` by one, above would leave a hole of unwritten slots. It also
// writes only below `size`: a full list has `len == size`, and its append
// would land past the reservation. The index
// lowering (ck_lower's `list_slot`) calls these when the check fails, the
// `exceeded` shape: an ordinary cross-module CkLang call, never a native leaf.

data IndexBound composes Error {
  ReadPastLength,
  WritePastLength
}

// The read raise: `xs[i]` with `i` outside `0..len`.
fn read_past_length() -> Unit effect Panic {
  Panic::raise(IndexBound::ReadPastLength, "a list read `xs[i]` named a slot at or past the list's length; a slot nobody wrote holds no value")
}

// The write raise: `xs[i] with mut v` with `i` outside `0..=len`, or at
// `size`.
fn write_past_length() -> Unit effect Panic {
  Panic::raise(IndexBound::WritePastLength, "a list write `xs[i] with mut v` named no writable slot; write below `len` to overwrite, or at `len` below `size` to append")
}
