---
kind: decision
phase: concrete
subjects: [calls-and-lambdas, memory-layout]
named-by: user
born: 2026-10-16
session: 7748bca2-21bc-41ee-973b-22f955d6e25b
---
# Scalars pass in registers, aggregates by pointer, results into a caller slot, callee saves clobbers

## Why
Frames stay exact and the call tree provable.

## Edges
- part-of -> ckc-mir-frames
- built -> commit:0f263c65
