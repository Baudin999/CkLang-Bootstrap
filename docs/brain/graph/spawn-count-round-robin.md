---
kind: decision
phase: idea
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# At startup we decide how many concurrent versions of the actor are spawned, default 1; concurrency is round robin; variables local to a spawned actor

## Edges
- part-of -> bounded-actors
