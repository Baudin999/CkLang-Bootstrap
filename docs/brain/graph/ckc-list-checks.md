---
kind: decision
phase: concrete
subjects: [mutation-and-lists, proofs-and-safety]
named-by: agent
born: 2026-10-17
---
# List bounds are MIR statements with their own raise, like CheckFits

## Why
A check needs no temporary and no blocks of its own.

## Edges
- built -> commit:7d2eb15c
- part-of -> ckc-four-representations
