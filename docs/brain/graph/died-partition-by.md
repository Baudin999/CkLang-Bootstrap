---
kind: decision
phase: concept
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# Stateful actors get no partitionBy key over instances

## Why
It is too much ceremony; the answer is more actors.

## Edges
- part-of -> bounded-actors
- refines -> spawn-count-round-robin
