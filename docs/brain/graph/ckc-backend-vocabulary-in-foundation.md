---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-16
---
# RaiseKind, FloorOperation and IntegerFormat live in foundation

## Why
MIR, LIR and the emitters all share them.

## Edges
- built -> commit:ff63e4b7
- part-of -> ckc-four-representations
