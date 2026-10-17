---
kind: decision
phase: idea
subjects: [data-and-patterns]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# Data types are discriminated unions over records, not the Haskell sum types; Some<T> creates record Some<T> { value: T }, None creates record None

## Edges
- refines -> data-is-union-of-records
- built -> commit:0ea89fcc
