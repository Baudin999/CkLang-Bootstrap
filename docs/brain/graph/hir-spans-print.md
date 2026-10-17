---
kind: decision
phase: concrete
subjects: [compiler-pipeline, tooling-and-tests]
named-by: agent
born: 2026-10-10
---
# ckc hir --spans prints every span and hidden field and tests pin whole lines

## Why
A substring let wrong spans pass.

## Edges
- part-of -> ckc-hir-layer
- built -> commit:351edb51
- built -> commit:cbedcb92
