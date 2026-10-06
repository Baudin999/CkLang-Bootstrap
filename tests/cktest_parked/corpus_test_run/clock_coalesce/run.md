# Run — clock_coalesce

Carried over from the retired `clock_coalesce_run.rs`, which asserted this by hand.

The **`MA3c-0` catch-up gate** (`docs/decisions/decisions-scheduler-model.md`
§"Multi-period catch-up", LOCKED 2026-07-05): a caller stalled past
SEVERAL tick intervals gets exactly ONE late fire, and `Clock::check_due`
RE-ANCHORS the entry to `now + interval` — missed periods are skipped,
never delivered as a burst.

The stone (`corpus/clock_coalesce`) carries the proof as an exact-value
chain (the `mailbox_ring` pattern) — register a 20 ms tick, `Time::sleep`
70 ms (three intervals missed), then:

- ONE `check_due` pass → exactly ONE enqueue, payload verified by dequeue
(a burst would enqueue three and break the `fired == 1` check);
- a SECOND immediate pass → NOTHING (the discriminator the superseded
`next_due += interval` semantics fails: its entry, walked to +40 ms
with now ≈ +70 ms, would still be due and fire again);
- `Clock::next_due` strictly positive (re-anchored into the future, not
stepped one interval into the past where the wait floors to 0);

all six checks hold → **exit 42**. This gate asserts that exit, the
freestanding sibling-gate properties (empty `NEEDED`, empty `nm -u`, no
libc/`ck_rt` symbols, low KB), and a wall-clock LOWER bound of the 70 ms
stall around a timed container re-exec (the sleep is REAL TIME; exec
overhead only adds, so only the lower bound is asserted — the
`clock_tick_run.rs` measurement pattern, compile time kept out by
re-exec'ing the already-linked binary).

Docker + host binutils are hard requirements, so this is not `#[ignore]`d;
a process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
