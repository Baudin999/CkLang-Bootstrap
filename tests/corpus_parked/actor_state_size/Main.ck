// actor_state_size — the state-as-record SIZE stone. An actor's `state { }`
// block IS an ordinary record (owner, 2026-07-21: "zero difference between
// `let x: u8 = 1` and `state { x: u8 }`"); its size is the Σ of its fields'
// sizes by the ONE generic record-layout law, exactly as any record. Two
// 8-byte `Int` fields ⇒ a 16-byte state region, computed at compile time and
// surfaced by `ckc run --mem` / `ck_driver::compile::actor_arena_size`.
//
// The spawn body is empty: this stone gates the SIZE calculation, not state
// mutation (which threads the record as a `let mut` — the next slice).

mod Main

actor Main {
  state {
    acc:  Int = 3,
    seen: Int = 2,
  }

  fn spawn() -> Unit {}

  test {}
}
