---
kind: decision
phase: idea
subjects: [compiler-pipeline]
named-by: claude
born: 2026-10-07
session: e12ec965-c196-4fd4-8571-17e3f73359b3
---
# We sort items by kind once per source file, in the AST, and the checker visits them through IItemVisitor in source order

## Edges
- built -> commit:b5d61f8c
- implements -> type-facts-and-visitors
