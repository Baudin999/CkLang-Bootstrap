---
kind: decision
phase: idea
subjects: [compiler-pipeline, tooling-and-tests]
named-by: agent
born: 2026-10-06
---
# No compiler layer names a later layer, not even through the shared parent namespace; scripts/check-layers.sh gates it

## Edges
- built -> commit:27a613ac
