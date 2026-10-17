---
kind: decision
phase: concrete
subjects: [proofs-and-safety, compiler-pipeline]
named-by: agent
born: 2026-10-16
---
# We keep RaiseKind in hir/checked beside FloorLeaf

## Why
MIR and LIR both name run-time errors.

## Edges
- built -> commit:3cd40d9e
