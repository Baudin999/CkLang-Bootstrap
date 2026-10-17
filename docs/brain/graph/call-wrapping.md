---
kind: decision
phase: idea
subjects: [calls-and-lambdas]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# We inline calls as much as possible; otherwise we wrap: the callee becomes a fn inside the caller, specialised to the caller's plex

## Edges
- refines -> inline-not-copy
