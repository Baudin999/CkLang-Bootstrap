---
kind: information
subjects: [compiler-pipeline, tooling-and-tests]
named-by: agent
born: 2026-10-10
---
# Every cktest holds resolver and checker to agree on names

## Why
The AST checker is the oracle until the checker reads the HIR.

## Edges
- part-of -> ckc-hir-layer
