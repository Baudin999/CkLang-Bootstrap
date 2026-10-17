---
kind: decision
phase: concrete
subjects: [traits-and-guards, types-and-generics]
named-by: agent
born: 2026-10-14
---
# Guard calls fit their arguments like any call

## Why
A trait method's own type parameters pin from arguments.

## Edges
- built -> commit:d8f7f0d2
- part-of -> impl-type-parameters-one-identity
