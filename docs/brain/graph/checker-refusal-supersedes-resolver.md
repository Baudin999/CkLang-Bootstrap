---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-14
---
# A checker refusal at a resolver refusal's place replaces it

## Why
The checker knows the types the resolver did not.

## Edges
- built -> commit:a1c67fa2
