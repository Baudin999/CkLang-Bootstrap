// actor_state_size — the state-as-record SIZE stone. An actor's persistent
// state IS an ordinary record (owner, 2026-07-21: "zero difference between
// `let x: u8 = 1` and a state field"); its size is the Σ of its fields' sizes
// by the ONE generic record-layout law, exactly as any record. The surface is
// the actor-scope `let mut` binding (plan_actor_state.md §2) — it RETIRED the
// `state { }` block (owner, 2026-07-23; `ck_parser::actor_decl`), so the two
// fields are written as two ordinary `let mut` statements.
//
// Two 8-byte `Int` fields, plus the two header words the §2a desugar appends
// to EVERY actor record (`id` and `sup`, the Supervisor registry base), ⇒ a
// 32-byte state region, computed at compile time and surfaced by
// `ckc run --mem` and by `ckc sizes` (which prints the four fields by name).
//
// The spawn body is empty: this stone gates the SIZE calculation, not state
// mutation (that is `actor_state`).

mod Main

actor Main {
  let mut acc:  Int = 3;
  let mut seen: Int = 2;

  fn spawn() -> Unit {}

  test {}
}
