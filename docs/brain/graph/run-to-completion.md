---
kind: decision
phase: concept
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# A call runs uninterrupted up to an await, then its frame waits in its slot

## Why
That is best for cache locality and performance.

## Edges
- refines -> receives-share-event-loop
- part-of -> bounded-actors
