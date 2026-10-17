---
kind: decision
phase: concrete
subjects: [memory-layout]
named-by: agent
born: 2026-10-08
---
# A slot in a register keeps its image offset, still shown by ckc memory

## Why
The image is the spill home under the register law.

## Edges
- built -> commit:82e66576
- refines -> application-image
- part-of -> memory-shows-every-slot
