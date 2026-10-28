---
kind: idea
subjects: [memory-layout, goals-and-principles]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# No heap, no borrowing, no other concepts: deterministic memory management through plexes only; the bounded heap<N> is the one exception

heap<N> is bounded and allocated at start, like every other region. It exists for input that cannot be known in advance, such as processing a directory of files, and it is made difficult on purpose.

## Edges
- part-of -> plex-memory
- example -> file:tests/examples/compiler001/compiler/Compiler.ck
