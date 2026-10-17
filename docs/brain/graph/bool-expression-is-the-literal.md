---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-08
---
# One BoolExpression holds true and false, the comprehension's missing filter its synthetic true

## Why
Two nodes would duplicate every visitor body.

## Edges
- built -> commit:44c5e8dc
