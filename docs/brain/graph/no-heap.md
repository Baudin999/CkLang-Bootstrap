---
kind: idea
subjects: [memory-layout, goals-and-principles]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# No heap, no borrowing, no other concepts: deterministic memory management through plexes only; the bounded heap<N> is the one exception

heap<N> is not gone, but it is for really special cases. The idea is that 80% of all programs do not need it. When we present the language, the heap comes at the end, as the exception, never as part of how memory works.

## Edges
- part-of -> plex-memory
