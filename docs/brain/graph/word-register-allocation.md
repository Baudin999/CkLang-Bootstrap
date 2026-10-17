---
kind: decision
phase: concrete
subjects: [memory-layout]
named-by: agent
born: 2026-10-08
---
# Allocation gives a slot a register when its function calls nothing and every use is whole-width

## Why
Then no save convention is needed.

## Edges
- built -> commit:82e66576
- built -> commit:19bf04ee
- implements -> register-law
