// let_mut_local — the `let mut` + `with mut` LOCAL-mutation stone, now LIVE.
//
// A mutable scalar local: bind with `let mut`, then mutate in place with the
// single mutation operator `with mut` (syntax.md · "Mutation: `with` and `with
// mut`"). There is no bare `=` reassignment by design — `i with mut 6` IS the
// sanctioned "i = 6", and `i with mut i + 1` is the O(1) accumulator idiom.
//
// The `let mut` binding form, the declared-mut check (`with mut` on a non-`mut`
// local is E0746), and the lowering all landed: a `let mut` binding is FIXED
// MEMORY — a one-word frame slot — and `with mut` lowers by the SAME generic
// store law an actor `state` field uses (a Floor-IR `Store` through the floor's
// memory leaves; owner ruling, 2026-07-18). Mutation stays a visible store —
// that is the point. The loop-carried / accumulator / match-arm / nested shapes
// ride the same slot law (exercised by `let_mut_loops`).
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
