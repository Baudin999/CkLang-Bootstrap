---
kind: decision
phase: concept
subjects: [traits-and-guards]
named-by: user
born: 2026-10-08
session: d0aa84a3-94e9-408e-bb47-d0d2d65b561a
---
# A trait as a type holds in parameters only; let x: Foo or a field f: Foo is refused

## Why
It needs a vtable.

## Edges
- part-of -> generics-is
- refines -> guards-without-vtable
