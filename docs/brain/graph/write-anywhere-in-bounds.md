---
kind: decision
phase: idea
subjects: []
named-by: user
born: 2026-10-17
session: f258f538-01d7-449d-807b-beab3dd7acc1
---
# We let mut xs[i] with v write any slot inside the list's bounds; the slot need not be initialized

## Edges
- refines -> list-shape-fixed-while-used
- built -> commit:a40c0e69
- built -> commit:0409d12e
