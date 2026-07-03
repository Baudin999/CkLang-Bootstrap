// for_loop — the MA1.2b `for` stone: bounded iteration over BOTH lowered
// iterable shapes, accumulating through the Memory floor (no `let mut` —
// loop state lives in a region word), exiting with the accumulated value.
//
// The first loop walks a literal-endpoint range: `0..5` contributes
// 0+1+2+3+4 = 10 (exclusive end — `4 < 5` is the last pass). The second
// walks a LIST LITERAL — the one list shape whose length is static (a list
// value carries no runtime length; LC4's one buffer-pointer word), each
// element loaded at `buffer + i × stride` into the binder: 10+11+11 = 32.
// Total 42 — the value IS the process exit code, so `exit == 42` proves the
// range trip count, the list element loads, the binder binding, and both
// back-edges all lowered right. Both loops are statically bounded (bounded
// by construction — no runtime guard, unlike `while<N>`'s enforced
// declaration). Gated by `ck_driver/tests/for_loop_run.rs`.

mod Main

fn main() -> Int {
  let cell = Memory::os_acquire(64);
  for i in 0..5 {
    let v = Memory::load::<Int>(Memory::handle_at::<Int>(cell, 0));
    Memory::store::<Int>(Memory::handle_at::<Int>(cell, 0), v + i);
  }
  for x in [10, 11, 11] {
    let v = Memory::load::<Int>(Memory::handle_at::<Int>(cell, 0));
    Memory::store::<Int>(Memory::handle_at::<Int>(cell, 0), v + x);
  }
  Memory::load::<Int>(Memory::handle_at::<Int>(cell, 0))
}
