---
kind: decision
phase: concrete
subjects: [types-and-generics, compiler-pipeline]
named-by: agent
born: 2026-10-17
---
# The checker owns the instance set and which code runs in one

## Why
A second rule let tomir lower calls the checker never resolved.

## Edges
- built -> commit:5fa778d5
- part-of -> ckc-four-representations
- refines -> ckc-mono-instances
- built -> commit:35410bef
