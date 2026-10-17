---
kind: decision
phase: idea
subjects: [compiler-pipeline]
named-by: claude
born: 2026-10-07
session: e12ec965-c196-4fd4-8571-17e3f73359b3
---
# No empty item visit: a kind refused earlier throws as unreachable; a kind declared by an earlier pass throws unless that pass resolved it

## Edges
- refines -> checking-in-source-order
- built -> commit:9f0f35ec
