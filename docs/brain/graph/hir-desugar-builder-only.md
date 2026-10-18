---
kind: information
subjects: [compiler-pipeline, syntax]
named-by: agent
born: 2026-10-14
---
# The HIR builder alone desugars and the AST holds only what the source writes

## Why
The parser built trees the HIR re-read by shape.

## Edges
- part-of -> hir-core-forms
