---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# A second declaration holds its own symbol and is listed refused

## Why
The name is fine, only the table holding it twice is wrong.

## Edges
- built -> commit:617a3ea0
- part-of -> hir-resolver-layer
