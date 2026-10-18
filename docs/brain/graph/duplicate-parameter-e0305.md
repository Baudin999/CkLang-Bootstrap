---
kind: information
subjects: [compiler-pipeline, calls-and-lambdas]
named-by: agent
born: 2026-10-10
---
# A parameter list declares each name once, refused as E0305

## Why
Neither resolver nor checker refused duplicates.

## Edges
- part-of -> hir-resolver-layer
