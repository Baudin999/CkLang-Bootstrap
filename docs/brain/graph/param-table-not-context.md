---
kind: decision
phase: idea
subjects: [calls-and-lambdas, compiler-pipeline]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# One compile-time table keyed by fn_param says what a parameter means: a substituted value like 10, or the slot double_n; no context swapping

## Edges
- part-of -> fn-param-names
- refines -> call-substitution
