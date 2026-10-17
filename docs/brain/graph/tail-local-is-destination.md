---
kind: decision
phase: idea
subjects: [calls-and-lambdas, memory-layout]
named-by: agent
born: 2026-10-06
---
# A callee's tail local takes no slot; it is the caller's destination from its let on

## Edges
- built -> commit:3bf27c53
- refines -> inline-not-copy
