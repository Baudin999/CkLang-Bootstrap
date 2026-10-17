---
kind: decision
phase: concrete
subjects: [compiler-pipeline, calls-and-lambdas]
named-by: agent
born: 2026-10-10
---
# Locals and lambdas carry an Owner slot, lambdas a Captures slot

## Why
Lowering names locals by owner and Scopes goes.

## Edges
- built -> commit:003f6ef2
- part-of -> hir-resolver-layer
