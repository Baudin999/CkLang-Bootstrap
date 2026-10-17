---
kind: decision
phase: idea
subjects: [calls-and-lambdas]
named-by: agent
born: 2026-10-06
---
# flow/ layer: one decision per call, inline (single site, leaf <=8 ops) or wrap (one specialization per aggregate binding), with its reason

## Edges
- built -> commit:90ebdb8f
- implements -> inline-or-wrap-algorithm
