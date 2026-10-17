---
kind: decision
phase: idea
subjects: [traits-and-guards]
named-by: user
born: 2026-10-08
session: d0aa84a3-94e9-408e-bb47-d0d2d65b561a
---
# We do not add fn X(t: Foo) as sugar for a guarded T yet: strip what is not needed, it is an optimization for later

## Edges
- serves -> sub-10ms-compiles
- part-of -> generics-is
