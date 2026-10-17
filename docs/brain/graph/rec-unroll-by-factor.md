---
kind: decision
phase: idea
subjects: [calls-and-lambdas]
named-by: claude
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# rec<N> keeps N data frames; the code is unrolled K times to fit the instruction cache: ordinary loop unrolling by a factor applied to recursion

## Edges
- part-of -> recursion-allowed
- refines -> proof-engine-unrolls
