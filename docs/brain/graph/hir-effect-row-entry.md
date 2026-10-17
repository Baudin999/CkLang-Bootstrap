---
kind: decision
phase: concrete
subjects: [compiler-pipeline, effects-and-config]
named-by: agent
born: 2026-10-10
---
# An effect row entry is a name or a path

## Why
Each entry names a declared effect the resolver binds to it.

## Edges
- built -> commit:144e8bdf
- part-of -> hir-resolver-layer
- built -> commit:faa2a87f
- built -> commit:9e065c80
