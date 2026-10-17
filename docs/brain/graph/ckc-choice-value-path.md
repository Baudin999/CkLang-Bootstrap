---
kind: decision
phase: concrete
subjects: [data-and-patterns, compiler-pipeline]
named-by: agent
born: 2026-10-17
---
# if and match share one value path storing each tail into the destination

## Why
A match value is an if with more arms.

## Edges
- built -> commit:a7b50601
- part-of -> ckc-four-representations
