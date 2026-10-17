---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# HirParameter splits into six kinds with Owner required everywhere

## Why
One node with four roles let a forgotten write pass the seal.

## Edges
- built -> commit:15e5da06
- part-of -> hir-resolver-layer
- built -> commit:89a73310
- built -> commit:d821306c
