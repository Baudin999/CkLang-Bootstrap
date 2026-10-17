---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# A slot names its pass and is sealed by walking the program

## Why
An unwritten slot must fail the seal, so no pass skips nodes.

## Edges
- built -> commit:9416dfc2
- part-of -> ckc-hir-layer
- built -> commit:6efcea99
