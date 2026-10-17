---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: user
born: 2026-10-10
---
# Passes write results into write-once slots on HIR nodes, sealed before lowering

## Why
Side tables keyed by node drifted from the nodes.

## Edges
- part-of -> ckc-four-representations
- built -> commit:9416dfc2
