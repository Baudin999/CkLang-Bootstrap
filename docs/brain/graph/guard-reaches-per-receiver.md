---
kind: decision
phase: idea
subjects: [traits-and-guards, calls-and-lambdas]
named-by: agent
born: 2026-10-08
---
# A guard-given method call is one call site per concrete receiver its specialisations pin; lowering picks it by receiver type, no vtable

## Edges
- built -> commit:56e736df
- refines -> guards-without-vtable
