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
// the bound and the exceeded path fires. The tail `Floor::write_bytes` never runs
// (no stdout). Gated by `ck_driver/tests/while_bound_exceeded_run.rs`.

mod Main

fn main() -> Unit {
  let cell = Alloc::os_acquire(64::<usize>);
  while<4> Floor::load::<Int>(Floor::handle_at(cell, 0::<u64>)) < 100 {
    Floor::store::<Int>(Floor::handle_at(cell, 0::<u64>), 1);
  }
  let out_len = Bytes::str_len("the bound was not enforced"::<String>);
  Floor::write_bytes(1::<i64>, Bytes::of_str("the bound was not enforced"::<String>), out_len::<i64>);
}
