---
kind: decision
phase: concept
subjects: [types-and-generics]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# Convert is only for conversions between domains, like currencies

## Why
Those need a rule; a coercion needs none and is never a Convert.

## Edges
- part-of -> lossy-is-named
