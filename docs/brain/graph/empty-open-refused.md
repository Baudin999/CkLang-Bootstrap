---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# An open symbol always lists a candidate and a name with none is refused

## Why
An empty open escaped the refusal leg.

## Edges
- built -> commit:8257eb2a
- part-of -> hir-resolver-layer
