// actor_state — the MA3c-2a stone: an actor's `state { … }` block is REAL
// persistent storage at the base of the actor's arena bump space
// (docs/actors.md · "State"; decisions-scheduler-model.md · "The scheduler
// is an actor": `state` = the post-state region words the per-dispatch
// watermark law resets to).
//
// The layout law: one word per field right after Arena.ck's two header
// words — `acc` at byte 16, `seen` at byte 24; the spawn-side init writes
// the cursor to 32 (the post-state watermark) and stores each field's
// declared default before this `spawn` body runs.
//
// What the ordinary `ckc run` proves (spawn-side, exact by crash-or-clean):
// `seen` reads its nonzero default (2), `with mut` — the SINGLE mutation
// operator — stores 2 + 5 = 7 in place, and the re-read of BOTH fields
// (3 + 7 = 10) feeds `verify`, which RAISES unless the sum is exactly 10 —
// a stale read, a lost write, an offset swap, or a skipped default each
// produce a different sum → exit 101 with the report on stderr. Clean run:
// exit 0 with the ordinary 5-event lifecycle stream.
//
// What the gate's probe adds (`ck_driver/tests/actor_state_run.rs` — the
// MA3c-1 synthetic-driver precedent, no kernel exists to dispatch yet):
// after running this spawn through the REAL path it dispatches the
// `receive<Int>` handler TWICE with the actor's real region as the first
// ABI word — d1 (m=4): 3 + 7 + 4 = 14, then `acc with mut acc + m` → 7;
// d2 (m=14): 7 + 7 + 14 = 28 — the write PERSISTED across dispatches;
// 14 + 28 = 42 is the exit, exact-value.

mod Main

trait Error { hint: String }

// The stone's own error shape (`data X composes Error` — the no-Exception
// rule): raised by `verify` when the state words are wrong.
data StateBroken composes Error {
  Wrong,
}

// The crash-or-clean discriminator: the Arena.ck value-position-match shape.
// `total` must be exactly `acc`'s default (3) + `seen`'s mutated value (7).
fn verify(total: Int) -> Int {
  match total == 10 {
    true  -> 0
    false -> Panic::raise(StateBroken::Wrong, "actor state did not hold: expected acc(3) + seen(2 with mut +5) == 10")
  }
}

actor Main {
  state {
    acc:  Int = 3,
    seen: Int = 2,
  }

  fn spawn() -> Unit {
    seen with mut seen + 5;
    let r = verify(acc + seen);
  }

  // The probe's cross-dispatch channel: read BOTH fields plus the message
  // word, then mutate `acc` with a message-derived value — the next
  // dispatch's read proves the store persisted in the state region.
  fn receive<Int>(m) -> Int {
    let r = (acc + seen) + m;
    acc with mut acc + m;
    r
  }

  test {}
}
