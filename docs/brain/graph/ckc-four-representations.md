---
kind: decision
phase: idea
subjects: [compiler-pipeline]
named-by: claude
born: 2026-10-10
session: edf1b2d8-9b57-43b4-86bb-d1a3467833f8
---
# ckc may build the HIR from the AST by its own visitor, check over the HIR, then lower to CFG IR and x86

## Edges
- part-of -> compiler-layer-order
