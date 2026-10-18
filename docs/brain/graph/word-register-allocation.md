---
kind: information
subjects: [memory-layout]
named-by: agent
born: 2026-10-08
---
# Allocation gives a slot a register when its function calls nothing and every use is whole-width

## Why
Then no save convention is needed.

## Edges
- implements -> register-law
