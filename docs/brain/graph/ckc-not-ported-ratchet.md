---
kind: decision
phase: concrete
subjects: [tooling-and-tests]
named-by: user
born: 2026-10-16
---
# We hold tests/not-ported.txt to a shrink-only gate leg

## Why
It is the one allow-list while the back end is rebuilt.

## Edges
- built -> commit:964f716b
- part-of -> ckc-four-representations
