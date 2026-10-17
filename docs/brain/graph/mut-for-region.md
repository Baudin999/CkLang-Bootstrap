---
kind: decision
phase: idea
subjects: [mutation-and-lists]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# mut for p in people { } makes a loop an imperative region, but not mut if; if and for are allowed inside mut blocks

## Edges
- part-of -> imperative-regions
- refines -> multi-field-update
- built -> commit:41aa4800
