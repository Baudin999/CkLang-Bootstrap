---
kind: decision
phase: idea
subjects: [calls-and-lambdas, types-and-generics]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# We take a lambda's parameter types from its typed slot: g.arcs.filter(a => a.src == v)

## Edges
- part-of -> lambda-syntax
- refines -> forward-inference
- built -> commit:eed20c2f
