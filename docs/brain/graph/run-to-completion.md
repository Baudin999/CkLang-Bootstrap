# run-to-completion

A call runs uninterrupted up to an await, then its frame waits in its slot, because that is best for cache locality and performance

- Kind: decision
- Phase: concept
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- refines -> receives-share-event-loop
- part-of -> bounded-actors
