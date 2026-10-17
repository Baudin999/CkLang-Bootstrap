---
kind: decision
phase: concept
subjects: [data-and-patterns]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# | sq: Square => binds the variant Square as its record; | Square: Square is refused

## Why
A binding may not shadow a variant.

## Edges
- part-of -> typed-whole-binding
- built -> commit:a107b6bf
- part-of -> no-shadowing
