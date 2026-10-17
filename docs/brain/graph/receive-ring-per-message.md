---
kind: decision
phase: idea
subjects: [actors, memory-layout]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# receive<M, N: Int>: N slots, one plex per call holding message, locals and await point; reserved at start, reset when done; default 1

## Edges
- part-of -> bounded-actors
- refines -> value-parameter-marked
