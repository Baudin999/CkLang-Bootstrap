---
kind: decision
phase: concrete
subjects: [calls-and-lambdas, memory-layout]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# A parameter is named by function and parameter, double_n, quad_m

## Why
Without recursion a function is never active twice at once.

## Edges
- refines -> static-frames
- built -> commit:885bb049
