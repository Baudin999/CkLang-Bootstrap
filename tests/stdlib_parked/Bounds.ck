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
// read out of it would be indistinguishable from a 0 someone stored. `mut xs[i]
// with v` writes only at or below `len`: below overwrites, at appends and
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

// The write raise: `mut xs[i] with v` with `i` outside `0..=len`, or at
// `size`.
fn write_past_length() -> Unit effect Panic {
  Panic::raise(IndexBound::WritePastLength, "a list write `mut xs[i] with v` named no writable slot; write below `len` to overwrite, or at `len` below `size` to append")
}

// The integer floor (V5, "integers have one semantics"). An integer operation
// computes at a type, and its answer is a value of that type or there is none:
// `i64::MAX + 1`, `0 - 1` at `u8` and `i64::MIN / -1` have none. The machine
// op would wrap, a number nobody wrote (Law 4), so the lowering tests the
// operands first (ck_lower's `call_guard`) and calls `overflowed` when there
// is no answer. A shift moves a bit pattern, and bits moved past its end are
// gone by definition; what has no answer is an amount outside `0..size`, which
// the machine masks, so `1 << 64` would answer 1: that calls
// `shifted_past_width`. A division or remainder by zero has no answer at
// any type: that calls `divided_by_zero`. A conversion (`x::u8`) carries a
// value, and a value its target type does not hold calls `overflowed`. All
// three are the `exceeded` shape: an ordinary cross-module CkLang call, never
// a native leaf.

data IntegerBound composes Error {
  Overflow,
  ShiftPastWidth,
  DivideByZero
}

// The arithmetic raise: `+ - *`, a negation or a signed division whose exact
// answer is not a value of its type, or a converted value its target type
// does not hold.
fn overflowed() -> Unit effect Panic {
  Panic::raise(IntegerBound::Overflow, "an integer operation has no answer at its type: the exact result is past the type's range, and nothing wraps")
}

// The shift raise: a shift amount outside `0..size` of the shifted type.
fn shifted_past_width() -> Unit effect Panic {
  Panic::raise(IntegerBound::ShiftPastWidth, "a shift amount is outside the shifted type's width; the machine would mask it to a different shift")
}

// The division raise: a division or remainder whose divisor is zero.
fn divided_by_zero() -> Unit effect Panic {
  Panic::raise(IntegerBound::DivideByZero, "a division or remainder by zero has no answer at any type")
}
