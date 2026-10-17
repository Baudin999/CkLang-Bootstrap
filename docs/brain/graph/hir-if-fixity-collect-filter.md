---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-14
---
# HirIf carries its operator's fixity and HirCollect builds its own filtered body

## Why
The resolver guessed infix and filter and body could disagree.

## Edges
- built -> commit:942789b4
- part-of -> hir-desugar-builder-only
