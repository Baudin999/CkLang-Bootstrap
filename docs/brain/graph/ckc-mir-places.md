---
kind: decision
phase: concrete
subjects: [memory-layout, compiler-pipeline]
named-by: agent
born: 2026-10-17
---
# A scalar inside a non-word local is a MirPlace with offset, index and stride

## Why
Layout/ must answer every offset and stride.

## Edges
- built -> commit:7d2eb15c
- part-of -> ckc-four-representations
