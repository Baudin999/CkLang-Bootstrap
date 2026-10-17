---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# A symbol points at its declaring HIR node or lists open candidates

## Why
Only types settle variants, cases, fields and methods.

## Edges
- built -> commit:263edc30
- part-of -> ckc-hir-layer
