---
kind: decision
phase: concrete
subjects: [traits-and-guards]
named-by: agent
born: 2026-10-10
---
# An operator's witness binds with its type parameters outside the parameter scope

## Why
It names a settled impl, never a value.

## Edges
- built -> commit:f9eeb7d2
- part-of -> hir-resolver-layer
