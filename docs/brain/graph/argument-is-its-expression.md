---
kind: decision
phase: concept
subjects: [calls-and-lambdas]
named-by: user
born: 2026-10-09
session: e8581384-c805-489c-9cb3-e14fa5d98c22
---
# An argument passes as its expression, mul a b, computed where the parameter is read

## Why
Then an unread parameter takes no slot.

## Edges
- part-of -> substitution-is-the-speed
- refines -> call-substitution
- serves -> great-not-optimized
