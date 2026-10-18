---
kind: information
subjects: [mutation-and-lists, memory-layout]
named-by: agent
born: 2026-10-17
---
# A List<T, N> local is stored in its layout's bytes and never takes a register

## Why
Only a word slot can live in one.

## Edges
- part-of -> ckc-four-representations
