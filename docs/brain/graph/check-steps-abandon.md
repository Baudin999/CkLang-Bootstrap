---
kind: information
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-14
---
# The driver runs the check as steps and a refused step abandons its tree

## Why
Every refusal is reported and only the driver catches.

## Edges
- part-of -> checker-reports-all
