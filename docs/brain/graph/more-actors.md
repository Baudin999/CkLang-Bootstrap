# more-actors

Split state: 20 CounterReceivers and one CounterStore with a very large queue because it's cheap; the answer is usually more actors, no partition ceremony

- Kind: decision
- Named-by: user
- Born: 2026-10-07
- Session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94

## Edges
- refines -> spawn-count-round-robin
- refines -> bounded-actors
- part-of -> bounded-actors
