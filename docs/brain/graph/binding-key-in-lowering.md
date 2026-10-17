---
kind: decision
phase: concept
subjects: [calls-and-lambdas, compiler-pipeline]
named-by: agent
born: 2026-10-06
---
# A specialization is keyed by the lowered binding's places

## Why
A symbolic key is unsound once a caller inlines twice.

## Edges
