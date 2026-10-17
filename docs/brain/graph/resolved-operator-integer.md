---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-08
---
# ResolvedOperator.Integer gives the integer a leaf works at, Bool's read from its Floor leaf

## Why
Fold and lowering then share one place.

## Edges
- built -> commit:f9013c05
- follows -> stdlib-primitives
