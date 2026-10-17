---
kind: decision
phase: concrete
subjects: [memory-layout]
named-by: agent
born: 2026-10-16
---
# We give every scalar MIR local one 8-byte frame word

## Why
The LIR reads words.

## Edges
- built -> commit:3cd40d9e
- part-of -> ckc-mir-frames
