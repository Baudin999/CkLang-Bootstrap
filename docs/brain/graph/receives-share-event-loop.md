# receives-share-event-loop

An actor's receives share one event loop on one thread, like JavaScript; fields are shared by all frames and mutate even while one awaits

- Kind: decision
- Phase: idea
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- part-of -> bounded-actors
- refines -> receive-ring-per-message
