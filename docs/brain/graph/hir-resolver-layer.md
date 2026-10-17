---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# Name resolution runs as layer resolve between hir and checker

## Why
Names are settled once before types and never inside the checker.

## Edges
- built -> commit:0c2e27e5
- part-of -> ckc-four-representations
- built -> commit:f8c72a25
