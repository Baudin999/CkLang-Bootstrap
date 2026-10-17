---
kind: decision
phase: idea
subjects: [types-and-generics, compiler-pipeline]
named-by: agent
born: 2026-10-08
---
# Substitution takes a fn-to-types map, no callback; NameTable keeps the open instance's map, which breaks the NameTable-Substitution cycle

## Edges
- built -> commit:939a8e97
- refines -> type-parameter-names-in-nametable
