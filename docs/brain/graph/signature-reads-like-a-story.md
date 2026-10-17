---
kind: decision
phase: concrete
subjects: [syntax, traits-and-guards]
named-by: user
born: 2026-10-08
session: d0aa84a3-94e9-408e-bb47-d0d2d65b561a
---
# fn X<T>(t: T) where T is Foo effect Panic -> Unit, one where with a clause per parameter

## Why
It reads like a story.

## Edges
- part-of -> generics-is
- refines -> personal:thinks-in-shapes
- built -> commit:c7148cc6
