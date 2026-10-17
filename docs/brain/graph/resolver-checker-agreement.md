---
kind: decision
phase: concrete
subjects: [compiler-pipeline, tooling-and-tests]
named-by: agent
born: 2026-10-10
---
# Every cktest holds resolver and checker to agree on names

## Why
The AST checker is the oracle until the checker reads the HIR.

## Edges
- built -> commit:421a47aa
- part-of -> ckc-hir-layer
- built -> commit:5de00928
- built -> commit:dd4969ec
- built -> commit:fbbae60d
- built -> commit:67b4a033
- built -> commit:5c846d18
