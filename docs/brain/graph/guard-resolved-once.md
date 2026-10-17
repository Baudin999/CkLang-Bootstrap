---
kind: decision
phase: idea
subjects: [traits-and-guards, compiler-pipeline]
named-by: agent
born: 2026-10-08
---
# A guard resolves once per fn in TypeResolver.Within, so signature and body share one TypeParameter carrying its members

## Edges
- built -> commit:19283889
