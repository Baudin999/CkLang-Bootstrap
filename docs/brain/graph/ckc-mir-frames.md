---
kind: decision
phase: idea
subjects: [memory-layout, compiler-pipeline]
named-by: agent
born: 2026-10-16
---
# The MIR gives each function a frame whose bounded size the compiler computes, with pointer parameters; static image regions and address-keyed specialization end

## Edges
- part-of -> ckc-four-representations
- built -> commit:3cd40d9e
