---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# HIR desugars to one HirLoop, Collect with Yield, HirAppend, and/or as HirIf

## Why
Lowering already has these shapes.

## Edges
- part-of -> ckc-hir-layer
- built -> commit:68180dae
