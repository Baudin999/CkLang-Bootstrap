---
kind: information
subjects: [compiler-pipeline, types-and-generics]
named-by: agent
born: 2026-10-17
---
# tomir reads checker types only through FunctionInstance and Substitution.Of

## Why
A second substitution could lower a type the checker never decided.

## Edges
- part-of -> ckc-four-representations
