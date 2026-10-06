# Run — receive_recurs

**The recurrence is MESSAGES ARRIVING.** This app is the rewrite of the parked
`scheduler_tick` stone (T16): its thesis survived, its kernel did not. The
premise it was written against — compiler-installed `mailbox: Region` /
`clock: Region` state fields, a timer table wired up behind them, and a
`Scheduler::run` entered after `spawn` — was deleted with the scheduler
(`4f918d37`) and is not coming back. Owner decisions D4/D7 replaced it with the
**per-actor drive**: every actor with a receive set registers one `Floor::tick`
in its own generated `ck_start` and drains **its own** mailboxes. There is no
central loop to hook, no scheduler object to hand a clock to, and no
`Clock::check_due` step. So the app is rewritten against what exists rather than
revived against what does not. Prose in `Ticker.ck`.

## What it holds that no other corpus app does

- `clock_tick` writes the recurrence itself, as a hand-written drive loop.
- `tick_counts` / `tick_two` write it as a hand-written `Floor::tick`
  registration inside `fn main`.
- `counter_inc` / `receive_many` pre-queue every message from the parent, so
  every arrival is already in the ring before the child's first drain.

Here there is **no `fn main`**, and the app's whole text names no clock, tick,
handle, interval or loop. `Main` sends **one** message. Arrivals 2, 3 and 4 are
created by the handler, from inside the handler, via `self.send` — so they can
only be observed if a self-send made *during* a dispatch survives the end of
that dispatch and is picked up by the **next** tick. A drain services the
messages resident when it began, so each hop costs one period and this app is
**four ticks** (~4 ms at the 1 ms default), not one. That is the reentrancy path
`drive.rs`'s disarm → drain → re-arm guard exists for, exercised from the app
side: the re-arm is what makes hop *k+1* happen at all.

## Why exit 0 is the count proof

Crash-or-clean, the parked stone's discipline kept intact:

- `settle` raises `Broken::WrongCount` unless exactly four `Tick`s were counted,
  so a lost arrival, a doubled dispatch, or a self-send the drive never picks up
  exits **101**, never 0.
- `Stray` is the **poison slot** — a second, distinctly-typed mailbox nothing
  ever fills. Reaching that handler at all is a routing failure and raises. It
  is a `record` rather than the parked stone's `receive<Int>`, because a scalar
  has no ABI row and cannot be a message type (E0307).
- The count is also printed, so a run that exited 0 with the wrong number would
  still be caught by stdout rather than passing silently.

Freestanding "Done when" properties are the sweep's universal invariant: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB.

```run
exit: 0
stdout: "arrivals: 4\n"
```
