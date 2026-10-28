---
kind: information
subjects: [memory-layout]
named-by: agent
born: 2026-10-17
---
# A record local lies in its layout's bytes and a field read is a field step on its place; LIR asks layout for the offset

## Why
Layout/ owns every offset.

## Edges
- part-of -> ckc-four-representations
- refines -> ckc-mir-places
