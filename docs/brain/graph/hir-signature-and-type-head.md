---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# A function's signature and a type declaration's head are HIR nodes

## Why
They recur across declarations.

## Edges
- part-of -> ckc-hir-layer
- built -> commit:351edb51
