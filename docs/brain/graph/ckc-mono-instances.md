---
kind: information
subjects: [types-and-generics, compiler-pipeline]
named-by: agent
born: 2026-10-17
---
# MirFunctionId indexes an instance of declaration and concrete types by equality

## Why
MIR is monomorphic, one instance per function and types.

## Edges
- part-of -> ckc-four-representations
- refines -> ckc-mir-callee-function-id
