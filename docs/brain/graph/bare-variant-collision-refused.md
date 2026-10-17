---
kind: decision
phase: concrete
subjects: [data-and-patterns]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# A bare variant colliding with a local of the same name is refused

## Why
There is no shadowing; Color::Red always works.

## Edges
- built -> commit:164011bf
- part-of -> no-shadowing
