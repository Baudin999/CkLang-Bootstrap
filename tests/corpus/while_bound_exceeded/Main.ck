// while_bound_exceeded — the MA1.2 bound-ENFORCEMENT stone (the `arena_oom`
// twin): a `while<N>` whose condition never goes false runs exactly N
// iterations, then the loop guard calls the live stdlib's
// `Bounds::exceeded`, whose REAL `Panic::raise(IterationBound::Exceeded, …)`
// rides the LC10 machinery. `main` installs no `trap`, so the raise
// propagates to the freestanding entry boundary — `<error>: <hint>` on
// STDERR, exit 101 — never a spin (the exact CPU burn
// decisions-scheduler-model.md bans: a declared bound that was not enforced
// would let this loop run forever) and never a silent exit 0.
//
// The condition reads a memory word the body pins at 1, so `1 < 100` holds
// on every evaluation; after the 4th iteration the guard's counter reaches
// the bound and the exceeded path fires. The tail `Sys::write` never runs
// (no stdout). Gated by `ck_driver/tests/while_bound_exceeded_run.rs`.

mod Main

fn main() -> Unit {
  let cell = Memory::os_acquire(64);
  while<4> Memory::load::<Int>(Memory::handle_at::<Int>(cell, 0)) < 100 {
    Memory::store::<Int>(Memory::handle_at::<Int>(cell, 0), 1);
  }
  Sys::write(1, "the bound was not enforced");
}
