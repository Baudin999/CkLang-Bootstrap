---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-16
---
# Each back-end stage names only its input stage

## Why
A fact a later stage needs must travel in the stage before it.

## Edges
- built -> commit:ff63e4b7
- part-of -> ckc-four-representations
