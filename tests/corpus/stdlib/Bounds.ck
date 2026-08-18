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
