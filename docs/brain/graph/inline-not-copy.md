---
kind: decision
phase: idea
subjects: [calls-and-lambdas, memory-layout]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# We do not copy, we inline: aggressive inlining, one plex reduces complexity; else lift the list to a const or a let mut

## Edges
- because -> single-flow-of-data
- refines -> static-frames
