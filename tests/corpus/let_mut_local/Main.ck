// let_mut_local — the `let mut` + `with mut` LOCAL-mutation stone, now LIVE.
//
// A mutable scalar local: bind with `let mut`, then mutate in place with the
// single mutation operator `with mut` (syntax.md · "Mutation: `with` and `with
// mut`"). There is no bare `=` reassignment by design — `i with mut 6` IS the
// sanctioned "i = 6", and `i with mut i + 1` is the O(1) accumulator idiom.
//
// The `let mut` binding form, the declared-mut check (`with mut` on a non-`mut`
// local is E0746), and the lowering all landed: a `let mut` binding is a
// REGISTER value threaded through Floor-IR block params, and `with mut` is an
// SSA rebind — mutation is ALU, no memory (the register law; owner ruling,
// 2026-07-18 option b). A scalar `let mut` provably never escapes (no
// address-of, no pointers to locals), so registers are exactly as deterministic
// as a store. The loop-carried / accumulator / match-arm / nested shapes ride
// the same register law (exercised by `let_mut_loops`). Actor `state` fields
// keep the store law — they are the persistent, observable mutable state.
//
// The observable check is the process exit code: `i` starts at 3, is rebound to
// 6, then advanced to 7, so `main` returns 7. Gated by `let_mut_local_run.rs`.
// (No Int→String formatter needed — the return value IS the observation, the
// `let_int` freestanding-gate pattern.)

mod Main

fn main() -> Int {
  let mut i: Int = 3;
  i with mut 6;
  i with mut i + 1;
  i
}
