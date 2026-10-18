---
kind: idea
subjects: [memory-layout, compiler-pipeline]
named-by: agent
born: 2026-10-06
---
# The layout/ layer, between checker and ir, is the only owner of sizes, alignments, offsets and strides

## Edges
- implements -> layout-heart
- implements -> list-definition
- extends -> compiler-layer-order
