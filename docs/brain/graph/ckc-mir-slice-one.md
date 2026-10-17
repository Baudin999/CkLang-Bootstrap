---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-16
---
# We build MIR from the HIR for scalar-only main bodies first

## Why
Delete-first needs a working vertical before calls.

## Edges
- built -> commit:3cd40d9e
- part-of -> ckc-four-representations
