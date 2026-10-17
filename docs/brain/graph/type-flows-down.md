---
kind: decision
phase: concept
subjects: [types-and-generics]
named-by: user
born: 2026-10-09
session: defb1a52-2588-4b3d-b096-716f9146cd9e
---
# A type flows only down from a written type into the expression in its place, never up or sideways

## Why
Inference never compiles fast enough.

## Edges
- refines -> expression-types
