---
kind: decision
phase: concrete
subjects: [syntax, types-and-generics]
named-by: agent
born: 2026-10-06
---
# Name<...> reads as type arguments only when :: or ( follows >, else as a comparison

## Why
Comparisons never chain.

## Edges
- built -> commit:8ca1d38c
- refines -> generic-path-syntax
