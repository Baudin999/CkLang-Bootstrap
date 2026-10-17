---
kind: decision
phase: idea
subjects: [traits-and-guards, data-and-patterns]
named-by: user
born: 2026-10-08
session: d0aa84a3-94e9-408e-bb47-d0d2d65b561a
---
# One impl per trait and type; specialise inside it with a type test on the arm, Some(t) where T is Area, never guarded impls

## Edges
- part-of -> generics-is
- refines -> match-tests-type
