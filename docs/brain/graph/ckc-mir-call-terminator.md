---
kind: decision
phase: concrete
subjects: [compiler-pipeline, calls-and-lambdas]
named-by: agent
born: 2026-10-16
---
# A call is a MirCall terminator with destination and return block

## Why
A call bounds a block for inlining and liveness.

## Edges
- built -> commit:0f263c65
- part-of -> ckc-four-representations
