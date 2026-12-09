---
kind: idea
subjects: [actors, time]
named-by: user
born: 2026-12-09
session: b946faf9-7b0e-4510-80ef-dad4698fcba8
---
# A tick is a message: a Metronome actor sleeps on a Clock effect, then sends Tick to the ticked actors and itself

A game server that ticks every 30 ms writes no tick function and the Supervisor knows nothing of ticks. A tick is a
`Tick { n }` message an actor receives with `receive<Tick, …>`. The ticks come from an ordinary actor, a Metronome:
its start sends it the first Tick, and each Tick it sleeps until its deadline on the `Clock` effect, moves the deadline
on by the period, sends the Tick to every ticked actor and the next Tick to itself, as Erlang's send_after to self.

`Clock` has `now()` and `sleepUntil(at)` on the monotonic clock. The real provider sleeps to an absolute deadline, so a
deadline already past returns at once: a late server catches up, and tick n stays n times the period with no branch on
lateness. The mock never sleeps, so a test runs a hundred ticks deterministically. The period is a const in source;
one Metronome serves every ticked actor, so they share one clock and one tick number.

The wait sits in the Metronome until network I/O arrives; then a wait inside an actor would block sockets mid-tick, and
the wait moves into the Supervisor as one wait over the timer and the sockets.

## Why
The user: "The reason why it can only work in an actor is that actors receive and send messages. That's how I want to
solve it." A tick that is a plain message needs nothing new in the compiler or the Supervisor, only the Clock effect.

## Edges
- relates-to -> bounded-actors
- relates-to -> run-to-completion
- relates-to -> provider-carries-its-mock
