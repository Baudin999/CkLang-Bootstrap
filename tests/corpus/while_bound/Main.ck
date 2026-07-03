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
  let cell = Memory::os_acquire(64);
  while<8> Memory::load::<Int>(Memory::handle_at::<Int>(cell, 0)) < 42 {
    let v = Memory::load::<Int>(Memory::handle_at::<Int>(cell, 0));
    Memory::store::<Int>(Memory::handle_at::<Int>(cell, 0), v + 7);
  }
  Memory::load::<Int>(Memory::handle_at::<Int>(cell, 0))
}
