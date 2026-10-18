---
kind: information
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-14
---
# Slot.Read throws on unwritten slots and Abandon is refusal-only

## Why
A compiling program must hold no abandoned or order-dependent slot.

## Edges
- part-of -> hir-write-once-slots
