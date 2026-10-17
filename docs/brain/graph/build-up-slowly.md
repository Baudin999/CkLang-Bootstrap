---
kind: decision
phase: concept
subjects: [goals-and-principles]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# We build up slowly, hard-coding types before the stdlib parses if needed but easy to remove

## Why
It avoids chicken-and-egg problems.

## Edges
- refines -> stdlib-option-b
