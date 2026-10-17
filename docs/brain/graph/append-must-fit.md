---
kind: decision
phase: concept
subjects: [mutation-and-lists, proofs-and-safety]
named-by: user
born: 2026-10-09
session: e8581384-c805-489c-9cb3-e14fa5d98c22
---
# An in-place append not proven to fit is a compile error, never a run-time raise

## Why
HFT, satellites, robotics and game engines cannot raise.

## Edges
- part-of -> types-hard-values-soft
- serves -> cklang-domains
- part-of -> no-runtime-raise
