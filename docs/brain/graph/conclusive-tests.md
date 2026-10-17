---
kind: decision
phase: concept
subjects: [proofs-and-safety, tooling-and-tests]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# Passing tests marked conclusive override a compilation error

## Why
Proof leaves gaps and a correct program must not be refused for them.

## Edges
- part-of -> integrity-check
- questions -> cktest-format
- because -> proof-leaves-gaps
