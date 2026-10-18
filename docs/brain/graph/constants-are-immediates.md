---
kind: information
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-08
---
# Lowering decides a constant is an operand the instruction carries

## Why
The emitter would otherwise need a def-use scan to undo slots.

## Edges
- serves -> wheel-sieve-55k
