---
kind: decision
phase: concept
subjects: [proofs-and-safety, effects-and-config]
named-by: user
born: 2026-10-09
session: e8581384-c805-489c-9cb3-e14fa5d98c22
---
# Calls in a known dead branch add no effects or cycles, though type-checked

## Why
Counting a branch that never runs would make false claims.

## Edges
- refines -> ckc-one-dead-branch-rule
