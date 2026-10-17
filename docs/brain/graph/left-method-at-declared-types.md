---
kind: decision
phase: concrete
subjects: [traits-and-guards]
named-by: agent
born: 2026-10-14
---
# A refused impl or method is left out at its trait's declared parameters

## Why
Zipping the impl key with receivers misfired on non-T receivers.

## Edges
- built -> commit:e50be434
- part-of -> refused-impl-method-answers-no-call
