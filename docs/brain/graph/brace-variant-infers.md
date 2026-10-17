---
kind: decision
phase: idea
subjects: [data-and-patterns, types-and-generics]
named-by: claude
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# ManyOption::Some { a: x, b: y, c: 3 } infers its type arguments from its fields, first generation, like Option::Some(5)

## Edges
- refines -> inference-generations
- built -> commit:94527e32
