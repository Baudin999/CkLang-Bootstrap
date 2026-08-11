// scheduler_tick — the MA3c-2b stone: the REAL tick, end to end through the
// KERNEL (decisions-scheduler-model.md · "The scheduler is an actor"). No
// `fn main` drives anything — the recurrence is MESSAGES ARRIVING:
//
// PARKED (2026-07-24, `4f918d37`): the kernel and Scheduler.ck this stone
// exercised were deleted; decisions-scheduler-model.md's status header
// records why and what supersedes it. Left here as history, not a target
// to revive as written — see tests/corpus_parked/README.md.
//
//   1. the actor declares the kernel wiring convention — `mailbox: Region` +
//      `clock: Region` state fields — so the compiler installs the two-word-
//      slot ring and the timer table, stores both handles into state BEFORE
//      `spawn` runs, and enters `Scheduler::run` after `spawn` returns;
//   2. `spawn` registers "every 25 ms, deliver the (tag 1, Msg::Tick)
//      envelope into my own mailbox" (`Clock::register2` — the slot tag is
//      hand-stamped in the bootstrap spelling; MA3c-3's send lowering stamps
//      it statically) and stores the handle in state (`with mut`);
//   3. the KERNEL parks (`nanosleep` — NOTHING SPINS), `check_due` enqueues
//      each due tick as an ordinary envelope, and the drain dispatches
//      `receive<Msg>` run-to-completion — each dispatch ends with the LOCKED
//      arena-cursor reset to the post-state watermark;
//   4. each dispatch builds a per-message TRANSIENT (the list literal — an
//      arena allocation): `ArenaHighWater` must report state + ONE
//      dispatch's transient, never ×4 — the reset's observable;
//   5. at the 4th tick the handler deregisters (the drain-exit trigger: no
//      queued message + no live registration) and `verify` RAISES unless
//      exactly 4 ticks counted — crash-or-clean, so exit 0 IS the count
//      proof (a lost dispatch parks forever, a burst breaks the wall-clock
//      bound, a wrong count exits 101).
//
// Deregister placement, stated honestly: the owner's sketch `defer`s the
// deregister inside `spawn`, with spawn's defer scoped to the ACTOR's
// lifetime. Today's `defer` is function-scoped — a spawn-frame defer would
// stop the tick before the kernel's first park — so the bootstrap spelling
// deregisters at K=4 in the handler (the drain-exit trigger); the
// actor-frame defer is the sugar slice that lands the sketch's spelling.
// The no-orphan law still holds: drain-exit is REACHED by the deregister,
// and a handler crash tears down the whole actor (clock and all).
//
// receive<Int> (tag 0) is the POISON slot: nothing ever sends an Int, so a
// mis-routed or corrupt envelope raises instead of silently counting.
//
// Gated by `ck_driver/tests/scheduler_tick_run.rs` (exit 0 + wall-clock ≥
// 4×25 ms + the exact ArenaHighWater + the 5-event lifecycle stream +
// freestanding).

mod Main

trait Error { hint: String }

// The scheduler message — Tick's wire word is its variant tag (1: Nop = 0,
// Tick = 1), so a swapped or zeroed payload word selects the WRONG arm and
// the guard raises (exact-value discrimination).
data Msg {
  Nop,
  Tick,
}

data TickBroken composes Error {
  Wrong,
}

data Poison composes Error {
  IntArrived,
}

// The count proof: raises unless exactly 4 ticks were counted when the
// deregister gate fired.
fn verify(n: Int) -> Int {
  match n == 4 {
    true  -> 0
    false -> Panic::raise(TickBroken::Wrong, "the deregister gate fired without exactly 4 counted ticks — a tick was lost or double-counted between the clock, the mailbox envelope, and the dispatch")
  }
}

// The payload-word proof: raises unless the dispatched message word selected
// the Tick arm (1) — a zeroed or swapped envelope word selects Nop (0).
fn must_tick(hit: Int) -> Int {
  match hit == 1 {
    true  -> 0
    false -> Panic::raise(TickBroken::Wrong, "the receive<Msg> handler got a payload word that is not Msg::Tick — the envelope's (tag, payload) pair was corrupted or mis-stamped at the register2 site")
  }
}

// The poison slot's arm: no Int message exists in this stone, so reaching
// this handler at all is a routing failure.
fn poison(n: Int) -> Int {
  Panic::raise(Poison::IntArrived, "the tag-0 receive<Int> slot dispatched, but this stone never sends an Int — the kernel routed an envelope to the wrong handler")
}

actor Main {
  state {
    mailbox: Region = 0,
    clock:   Region = 0,
    tick:    Int = 0,
    seen:    Int = 0,
    left:    Int = 4,
  }

  fn spawn() -> Unit {
    let t = Clock::register2(clock, 25000000, mailbox, 1, 1);
    tick with mut t;
  }

  // Tag 0 — the poison slot (see the header).
  fn receive<Int>(n) -> Unit {
    let p = poison(n);
  }

  // Tag 1 — the tick: build the per-dispatch transient (the reset's
  // observable), prove the payload word, count, and at the 4th tick fire
  // the one-pass deregister gate (`left` counts down; the gate pass drops
  // it to -1 so the `while<1>` bound holds) — the drain-exit trigger —
  // then verify the count (crash-or-clean).
  fn receive<Msg>(m) -> Unit {
    let xs = [seen, 7, 9];
    let hit = match m {
      Msg::Nop  -> 0
      Msg::Tick -> 1
    };
    let g = must_tick(hit);
    seen with mut seen + 1;
    left with mut left - 1;
    while<1> left == 0 {
      let d = Clock::deregister(clock, tick);
      let v = verify(seen);
      left with mut left - 1;
    }
  }

  test {}
}
