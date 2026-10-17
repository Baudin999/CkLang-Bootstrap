---
kind: decision
phase: concrete
subjects: []
named-by: agent
born: 2026-10-14
---
# An impl's type parameters live in one Head slot its methods take first

## Why
One T needs one identity.

## Edges
- built -> commit:eaa701fa
- part-of -> trait-method-signatures-written-once
