---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-14
---
# An if or a match written as a block's tail is marked `Ends`

## Why
Lowering's temporary lifetimes and the IR depend on it.

## Edges
- built -> commit:a1c67fa2
