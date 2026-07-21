// actor_state — the RUN gate for a stateful actor (owner, 2026-07-21: an
// actor's `state { }` block IS a `let mut state: State` record; "zero
// difference between `let x: u8 = 1` and `state { x: u8 }`"). A single actor
// whose `spawn` slot READS and MUTATES its `state` field in place, RUNning in
// pure CkLang over the ordinary record + `let mut` laws — no ambient cell, no
// state region address, no fact channel.
//
// The state field `count` is a record slot with a computed size (one 8-byte
// `Int` word), reached by being passed to the slot as a `let mut state` record.
// The spawn body reads `count` (its default, 0), stores `count + 40` in place,
// stores again (`count + 2`), then re-reads it into `verify` — which RAISES
// unless the re-read is exactly 42. A stale read, a lost store, or a skipped
// default each produce a different value → the raise fires → the lifecycle
// aborts. A CLEAN run (exit 0, the ordinary Main lifecycle on the meta stream)
// is the exact-value proof that the state record was built, mutated in place,
// and re-read correctly.

mod Main

trait Error { hint: String }

// The stone's own error shape (`data X composes Error` — the no-Exception
// rule): raised by `verify` when the re-read state word is wrong.
data StateBroken composes Error {
  Wrong,
}

// The crash-or-clean discriminator (the Arena.ck value-position-match shape):
// `total` must be exactly the mutated `count` (0 with mut +40 with mut +2 = 42).
fn verify(total: Int) -> Int {
  match total == 42 {
    true  -> 0
    false -> Panic::raise(StateBroken::Wrong, "actor state did not hold: expected count(0 with mut +40 with mut +2) == 42")
  }
}

actor Main {
  state {
    count: Int = 0,
  }

  fn spawn() -> Unit {
    count with mut count + 40;
    count with mut count + 2;
    let r = verify(count);
  }

  test {}
}
