---
kind: decision
phase: concrete
subjects: [mutation-and-lists, compiler-pipeline]
named-by: agent
born: 2026-10-14
---
# HirCollect.Filter refers to the if inside its loop body, not a child

## Why
The loop variable is in scope only there.

## Edges
- built -> commit:e6f9c0d3
- part-of -> hir-desugar-builder-only
