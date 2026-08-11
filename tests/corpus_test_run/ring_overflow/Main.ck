// ring_overflow — the `Ring.ck` crash twin (the `mailbox_full` / `arena_oom`
// pattern): enqueuing capacity+1 values fires `Ring.ck`'s REAL raise through
// the LC10 machinery, observed at the entry boundary.
//
// The ring is installed with capacity 2; the third enqueue finds every block
// live (`count == capacity`) and takes `guard_full`'s raising arm —
// `Panic::raise(RingFull::NoFreeBlock, …)` — the LOCKED decision
// (plan_actor_state.md §4, decisions-scheduler-model.md): an enqueue into a
// full ring raises immediately, with memory exactly as sized. NO backpressure
// (a parked value would be unaccounted state outside every declared bound), NO
// silent drop, NO allocation. `main` installs no `trap`, so the pending raise
// propagates past every frame to the freestanding entry boundary, which
// reports `<error>: <hint>` on STDERR and exits 101 — and the tail
// `Floor::write_bytes` never runs (no stdout): the raise BROKE the stack.
//
// Gated by `ck_driver/tests/ring_overflow_run.rs` — exit 101, stderr names
// `RingFull::NoFreeBlock`, stdout empty.

mod Main

fn main() -> Unit {
  let ring = Ring::install(2, 8);
  Ring::enqueue(ring, 1);
  Ring::enqueue(ring, 2);
  Ring::enqueue(ring, 3);
  let out_len = Bytes::str_len("unreachable: the third enqueue must raise"::String);
  Floor::write_bytes(1::i64, Bytes::of_str("unreachable: the third enqueue must raise"::String), out_len::i64);
}
