---
kind: decision
phase: concrete
subjects: [types-and-generics, proofs-and-safety]
named-by: agent
born: 2026-10-17
---
# Type tests on a type parameter are decided per instance by the dead-arm rule

## Why
A trait or union is never a runtime type.

## Edges
- built -> commit:d4736c53
- built -> commit:37d7d4ce
- part-of -> ckc-four-representations
