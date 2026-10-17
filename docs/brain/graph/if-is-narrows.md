---
kind: decision
phase: idea
subjects: [data-and-patterns]
named-by: user
born: 2026-10-08
session: d0aa84a3-94e9-408e-bb47-d0d2d65b561a
---
# We make if t is Foo narrow t in its block; the else narrows to is not Foo, refusing a Foo arm there

## Edges
- part-of -> generics-is
- refines -> no-unreachable-arm
