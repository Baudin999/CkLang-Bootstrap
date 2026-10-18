---
kind: information
subjects: [calls-and-lambdas, memory-layout]
named-by: agent
born: 2026-10-17
---
# A result stored in bytes takes the caller's destination address as hidden first parameter and returns no word

## Why
Results go into a caller slot.

## Edges
- part-of -> ckc-four-representations
- refines -> ckc-calling-convention
