# run-to-completion

A call runs uninterrupted up to an await; its frame then waits in its slot while other frames run; best for cache locality and performance

- Kind: decision
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- refines -> receives-share-event-loop
- part-of -> bounded-actors
