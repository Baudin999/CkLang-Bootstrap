---
kind: information
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# An AST visitor builds the HIR in layer hir before the checker

## Why
Checker, flow and lowering each re-asked the AST and drifted.

## Edges
- part-of -> ckc-four-representations
