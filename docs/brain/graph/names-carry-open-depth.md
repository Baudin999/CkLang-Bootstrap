---
kind: decision
phase: idea
subjects: [calls-and-lambdas, compiler-pipeline]
named-by: claude
born: 2026-10-07
session: e12ec965-c196-4fd4-8571-17e3f73359b3
---
# A function open twice at compile time, as in add(add(a,b),c), adds the depth to its names, like rec<N>: add_y at depth 2

## Edges
- refines -> rec-adds-depth
- built -> commit:885bb049
