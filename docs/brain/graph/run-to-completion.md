# run-to-completion

A receive runs to completion in the actor's event loop; best for cache locality and performance, and that's what we want

- Kind: decision
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- refines -> receives-share-event-loop
- part-of -> bounded-actors
