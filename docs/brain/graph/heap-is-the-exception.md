---
kind: decision
phase: concept
subjects: [memory-layout]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# heap<N> is bounded and allocated at start too

## Why
Undeterministic input like a directory of files must be processed; an exception, made difficult.

## Edges
- part-of -> plex-memory
- refines -> no-heap
- example -> file:tests/examples/compiler001/compiler/Compiler.ck
