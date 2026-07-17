// while_bound — the MA1.2 `while<N>` stone: a bounded loop RUNS, accumulating
// through the Memory floor, and exits with the accumulated value.
//
// There is no `let mut` — the SOLE mutation surface is `with`
// ([[project_mutation_model]]) — so loop state lives in MEMORY: a 64-byte
// region holds one counter word at offset 0 (zero-filled by `os_acquire`),
// the condition re-reads it every iteration, and the body advances it by 7.
// Six passes take it 0 → 42; the seventh evaluation reads `42 < 42` = false
// and exits the loop cleanly, comfortably inside the declared bound of 8
// (the bound is ENFORCED — see the `while_bound_exceeded` twin for the raise).
//
// The tail loads the word back: the value IS the process exit code, so
// `exit == 42` proves the CFG back-edge, the per-iteration condition
// re-evaluation, the body's stores, and the loop exit all lowered right.
// Machine-op leaves only (no calls beyond the pass-injected floor), so the
// binary is freestanding. Gated by `ck_driver/tests/while_bound_run.rs`.

mod Main

fn main() -> Int {
  let cell = Alloc::os_acquire(64::<usize>);
  while<8> Floor::load::<Int>(Floor::handle_at(cell, 0::<u64>)) < 42 {
    let v = Floor::load::<Int>(Floor::handle_at(cell, 0::<u64>));
    Floor::store::<Int>(Floor::handle_at(cell, 0::<u64>), v + 7);
  }
  Floor::load::<Int>(Floor::handle_at(cell, 0::<u64>))
}
