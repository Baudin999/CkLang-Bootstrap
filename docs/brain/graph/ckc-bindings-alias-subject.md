---
kind: decision
phase: concrete
subjects: [data-and-patterns, memory-layout]
named-by: agent
born: 2026-10-17
---
# Pattern bindings name stored values where they lie in the subject

## Why
The checker forbids binding arms writing locals the subject reads.

## Edges
- built -> commit:7d9fa1d5
- part-of -> ckc-four-representations
- built -> commit:55e2f189
