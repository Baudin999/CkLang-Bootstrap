---
kind: decision
phase: idea
subjects: [data-and-patterns]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# We pattern match on the record: None => 0, Some { a, b, c } => c; the arm knows the union

## Edges
- part-of -> unions-over-records
- built -> commit:3d2da475
