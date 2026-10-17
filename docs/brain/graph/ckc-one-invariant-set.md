---
kind: decision
phase: concrete
subjects: [tooling-and-tests]
named-by: agent
born: 2026-10-10
---
# Every cktest and ckc invariants hold a project to one set in driver/Invariants.cs

## Why
Two lists of invariants drift apart.

## Edges
- built -> commit:4cf2bcdd
- part-of -> hir-resolver-layer
- built -> commit:1281cada
- built -> commit:9ddf590c
