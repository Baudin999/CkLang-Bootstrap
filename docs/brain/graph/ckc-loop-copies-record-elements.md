---
kind: decision
phase: concrete
subjects: []
named-by: agent
born: 2026-10-17
---
# A for loop over records copies each element into the loop variable

## Why
The test asks for a copy, not an alias.

## Edges
- built -> commit:f101de8c
- part-of -> ckc-four-representations
