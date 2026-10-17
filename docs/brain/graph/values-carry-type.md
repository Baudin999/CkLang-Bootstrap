---
kind: decision
phase: concept
subjects: [types-and-generics, data-and-patterns]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# Values always carry their type at compile time

## Why
Matching needs it to work; at run time only a tag says which record.

## Edges
- part-of -> match-arm-knows-union
