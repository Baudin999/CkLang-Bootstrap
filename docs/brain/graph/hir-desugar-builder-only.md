---
kind: decision
phase: concrete
subjects: [compiler-pipeline, syntax]
named-by: agent
born: 2026-10-14
---
# The HIR builder alone desugars and the AST holds only what the source writes

## Why
The parser built trees the HIR re-read by shape.

## Edges
- built -> commit:e6f9c0d3
- part-of -> hir-core-forms
