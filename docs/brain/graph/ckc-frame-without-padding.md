---
kind: decision
phase: concrete
subjects: [memory-layout]
named-by: agent
born: 2026-10-16
---
# A frame reserves exactly its bytes with no alignment padding

## Why
The exact-frames Law forbids slack; only raise stubs realign.

## Edges
- built -> commit:ff63e4b7
- part-of -> ckc-mir-frames
