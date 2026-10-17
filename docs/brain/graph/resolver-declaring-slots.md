---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# Each declaration holds its one symbol in a Declares slot and every use points at it

## Why
Identity needs no side table.

## Edges
- built -> commit:617a3ea0
- part-of -> hir-symbol-hierarchy
- built -> commit:511d3ea7
