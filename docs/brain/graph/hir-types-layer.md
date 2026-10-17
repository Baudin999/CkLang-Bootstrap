---
kind: decision
phase: concrete
subjects: [compiler-pipeline, types-and-generics]
named-by: agent
born: 2026-10-14
---
# CkType, its guards and Substitution live in hir/types without AST

## Why
A HIR slot holds only types of hir or earlier.

## Edges
- built -> commit:a1c67fa2
- part-of -> ckc-four-representations
