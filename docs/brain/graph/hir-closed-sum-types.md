---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# Pattern, type argument, type and attribute are closed hierarchies with visitors

## Why
Optional fields could hold illegal states.

## Edges
- part-of -> ckc-hir-layer
- built -> commit:351edb51
