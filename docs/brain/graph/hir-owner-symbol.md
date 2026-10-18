---
kind: information
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# Every local's owner is a required OwnerSymbol: function, method, operator, constant or leaf

## Why
A null owner let a forgotten write pass.

## Edges
- part-of -> hir-resolver-layer
