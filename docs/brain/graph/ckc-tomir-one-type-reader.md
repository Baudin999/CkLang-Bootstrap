---
kind: decision
phase: concrete
subjects: [compiler-pipeline, types-and-generics]
named-by: agent
born: 2026-10-17
---
# tomir reads checker types only through FunctionInstance and Substitution.Of

## Why
A second substitution could lower a type the checker never decided.

## Edges
- built -> commit:0dc205de
- built -> commit:89c4e6c1
- part-of -> ckc-four-representations
- built -> commit:7f7aa4e2
- built -> commit:8eb99c61
- built -> commit:10fb35ac
