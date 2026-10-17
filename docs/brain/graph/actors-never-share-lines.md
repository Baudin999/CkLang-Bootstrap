---
kind: decision
phase: idea
subjects: [actors, memory-layout]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# Actors cannot share cache lines; sending messages is the ONLY way to share data

## Edges
- part-of -> bounded-actors
- part-of -> layout-heart
