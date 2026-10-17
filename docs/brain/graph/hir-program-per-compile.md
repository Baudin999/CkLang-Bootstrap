---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# Each compile builds one HirProgram of stdlib and project

## Why
A shared stdlib HIR would leak slots between tests.

## Edges
- part-of -> ckc-hir-layer
- built -> commit:37676dc4
