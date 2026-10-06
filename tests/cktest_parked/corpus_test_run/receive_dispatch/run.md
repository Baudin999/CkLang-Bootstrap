# Run — receive_dispatch

Revived from `corpus_parked/` (2026-08-11): three stale facts — `-> Int` returns violate `Receive<T,M>`'s `-> Unit`, bare-variant `data` has no ABI row so it cannot be a message payload, and the binder `c` collided with the desugar-injected receiver.

A compile-and-boot stone: it proves the receive shape resolves and links.

Its `spawn` calls `stop()` (T13, the per-actor drive). An actor with a receive
set registers a tick and is therefore live; program exit is the last
registration going away (`plan_actor_state.md` §3a), so an actor that never
stops keeps the program running for ever — correct for a server, wrong for a
stone with nothing to receive. Before the drive this app exited by accident,
because nothing drove the actor and so nothing noticed it was still alive.
Both handlers are still compiled into the binary and still nothing sends to
them; only the accident is gone.

```run
exit: 0
```
