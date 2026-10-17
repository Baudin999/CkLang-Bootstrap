---
kind: decision
phase: idea
subjects: [types-and-generics, compiler-pipeline]
named-by: agent
born: 2026-10-08
---
# Lowering opens each generic instance at its concrete types in NameTable, which answers what T means there, like any other name

## Edges
- built -> commit:ad0e82a2
- refines -> substitution-is-the-speed
