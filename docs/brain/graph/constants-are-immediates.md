---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-08
---
# Lowering decides a constant is an operand the instruction carries

## Why
The emitter would otherwise need a def-use scan to undo slots.

## Edges
- built -> commit:37784c48
- serves -> wheel-sieve-55k
