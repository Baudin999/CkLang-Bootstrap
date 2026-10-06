# Run — tick_counts

The gate for the ONE sanctioned non-1:1 floor grain, `Floor::tick`
(`plan_intrinsics.md` §2a, `plan_actor.md` §4). Prose in `Main.ck`.

**exit: 4** is the conjunction of four independent facts, multiplied together
so that any one of them failing yields 0 and fails the gate:

- the handler ran exactly four times (the count is the factor);
- `Floor::tick` returned immediately — the registration call itself took less
  than one 30 ms interval, so it registered and came back rather than looping;
- the four fires spanned at least four real intervals of wall clock — parked
  on `nanosleep`, never burst and never spun;
- the `id` capture (`7`) arrived at the handler intact.

The registration is torn down by `Tick::stop` through its `TickHandle` — the
tick lifecycle law — which is what ends the recurrence and lets the entry
return. A tick that could not be stopped would hang here rather than fail,
which is itself the deregistration gate.

```run
exit: 4
```
