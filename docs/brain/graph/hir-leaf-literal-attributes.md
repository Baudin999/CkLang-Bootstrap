---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: claude
born: 2026-10-10
---
# A leaf's attribute value is a literal and the HIR builder refuses anything else

## Why
The checker reads leaf attributes as literals.

## Edges
- built -> commit:fb3bf24c
- part-of -> hir-resolver-layer
