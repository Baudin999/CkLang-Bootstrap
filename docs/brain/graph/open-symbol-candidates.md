---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# OpenField and OpenMethod list same-named candidates

## Why
The receiver is already the node's child and the checker picks by its type.

## Edges
- built -> commit:617a3ea0
- part-of -> hir-symbol-hierarchy
