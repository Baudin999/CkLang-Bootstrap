---
kind: decision
phase: idea
subjects: [proofs-and-safety, mutation-and-lists]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# If even one operand is received through a mailbox instead of a const, we refuse an append that may not fit as an error

## Edges
- part-of -> types-hard-values-soft
- part-of -> append-must-fit
