---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# OwnerRule proves each owner is the enclosing declaration's very Declares symbol

## Why
Comparing name tokens let freshly minted owners pass.

## Edges
- built -> commit:619ecfc5
- built -> commit:2242dc45
- built -> commit:68a67581
- part-of -> hir-resolver-layer
