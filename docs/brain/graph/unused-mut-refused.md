---
kind: decision
phase: concept
subjects: [mutation-and-lists]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# The compiler refuses a variable marked mut but never changed

## Why
Then mut cannot spread unnoticed.

## Edges
- part-of -> imperative-regions
- built -> commit:16086449
- built -> commit:fa708992
