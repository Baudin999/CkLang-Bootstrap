---
kind: information
subjects: [compiler-pipeline, types-and-generics]
named-by: agent
born: 2026-10-14
---
# CkType, its guards and Substitution live in hir/types without AST

## Why
A HIR slot holds only types of hir or earlier.

## Edges
- part-of -> ckc-four-representations
