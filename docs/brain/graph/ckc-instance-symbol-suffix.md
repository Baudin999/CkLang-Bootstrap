---
kind: decision
phase: concrete
subjects: [types-and-generics, compiler-pipeline]
named-by: agent
born: 2026-10-17
---
# Instance N of a generic declaration is spelled .N in first-reach order

## Why
It is unique, deterministic and leaves other symbols unchanged.

## Edges
- built -> commit:0dc205de
- part-of -> ckc-four-representations
