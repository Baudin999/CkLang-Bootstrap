---
kind: information
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# Name resolution runs as layer resolve between hir and checker

## Why
Names are settled once before types and never inside the checker.

## Edges
- part-of -> ckc-four-representations
