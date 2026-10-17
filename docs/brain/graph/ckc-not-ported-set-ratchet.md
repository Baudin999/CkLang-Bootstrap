---
kind: decision
phase: concrete
subjects: [tooling-and-tests]
named-by: agent
born: 2026-10-16
---
# The not-ported list is compared as a set against 964f716b, HEAD and HEAD~

## Why
A count lets a fixed test hide a broken one.

## Edges
- built -> commit:9b5cc38c
- part-of -> ckc-not-ported-ratchet
