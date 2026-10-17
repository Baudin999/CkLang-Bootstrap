---
kind: decision
phase: concrete
subjects: [memory-layout]
named-by: agent
born: 2026-10-17
---
# A record local lies in its layout's bytes and a field read loads a MirPlace at a constant offset

## Why
Layout/ owns every offset.

## Edges
- built -> commit:ce95df14
- part-of -> ckc-four-representations
- refines -> ckc-mir-places
