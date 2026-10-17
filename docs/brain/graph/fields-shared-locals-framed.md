---
kind: decision
phase: idea
subjects: [actors, memory-layout]
named-by: user
born: 2026-10-16
session: d14af1ba-e33f-45dd-88e5-2338892e6c78
---
# Actor global fields get mutated even while something awaits, that's life; let statements inside receive are part of its frame

## Edges
- refines -> bounded-actors
