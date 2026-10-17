---
kind: decision
phase: concrete
subjects: [mutation-and-lists]
named-by: agent
born: 2026-10-17
---
# A list append reserves each element at the live length through the indexed write's one reserve

## Why
Past capacity must raise once.

## Edges
- built -> commit:44d20e10
- built -> commit:45f02ec5
- part-of -> ckc-four-representations
