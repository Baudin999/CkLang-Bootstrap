---
kind: information
subjects: [memory-layout]
named-by: agent
born: 2026-10-16
---
# A frame reserves exactly its bytes with no alignment padding

## Why
The exact-frames Law forbids slack; only raise stubs realign.

## Edges
- part-of -> ckc-mir-frames
