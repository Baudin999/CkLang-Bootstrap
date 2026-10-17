---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# We build HIR nodes with positional constructors

## Why
Cka then sees each node's parameters and a wrapper takes its span from what it wraps.

## Edges
- part-of -> ckc-hir-layer
- built -> commit:351edb51
