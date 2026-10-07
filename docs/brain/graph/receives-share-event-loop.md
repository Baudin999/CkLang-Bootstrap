# receives-share-event-loop

An actor's receive functions run concurrently on the same thread, an event loop just like JavaScript; they can mutate the same values, that's life

- Kind: decision
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- part-of -> bounded-actors
- refines -> receive-ring-per-message
