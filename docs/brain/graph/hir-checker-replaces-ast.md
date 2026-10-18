---
kind: information
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-14
---
# The checker reads only the HIR; the AST checker, NodeTables and agreement leg are deleted

## Why
The owner would rather break things than keep duplicates.

## Edges
- part-of -> ckc-four-representations
- part-of -> replace-not-beside
