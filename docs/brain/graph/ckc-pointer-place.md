---
kind: information
subjects: [memory-layout, compiler-pipeline]
named-by: agent
born: 2026-10-17
---
# An indirect place's base is a word local holding an address, one location concept through MIR, LIR and emitter

## Why
Aggregates pass by pointer.

## Edges
- part-of -> ckc-four-representations
- refines -> ckc-calling-convention
