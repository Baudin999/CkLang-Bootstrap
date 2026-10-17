---
kind: decision
phase: idea
subjects: [memory-layout, compiler-pipeline]
named-by: agent
born: 2026-10-06
---
# The layout/ layer, between checker and ir, is the only owner of sizes, alignments, offsets and strides

## Edges
- built -> commit:95d86fdd
- implements -> layout-heart
- implements -> list-definition
- extends -> compiler-layer-order
