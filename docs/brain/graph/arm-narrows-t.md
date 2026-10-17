---
kind: decision
phase: idea
subjects: [data-and-patterns, types-and-generics]
named-by: user
born: 2026-10-08
session: d0aa84a3-94e9-408e-bb47-d0d2d65b561a
---
# We narrow T in a type arm, not only t, so each arm answers its member as T; of course, t's type is T

## Edges
- refines -> type-arm-narrows-the-name
- built -> commit:57a0720e
