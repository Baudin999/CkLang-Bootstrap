---
kind: decision
phase: idea
subjects: [memory-layout]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# We allocate everything when the application starts, each at its correct offset, since the application is statically known after compilation

## Edges
- part-of -> plex-memory
