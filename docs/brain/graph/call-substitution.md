---
kind: decision
phase: concrete
subjects: [calls-and-lambdas]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# A call to a leaf is substituted, 10 + 10 for double(10)

## Why
It reduces the slots we reserve for the many variables we create.

## Edges
- refines -> inline-or-wrap-algorithm
- built -> commit:b61641d7
