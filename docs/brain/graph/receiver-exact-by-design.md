---
kind: decision
phase: concept
subjects: []
named-by: claude
born: 2026-10-06
---
# x.m() needs the receiver's exact type

## Why
The value alone picks the impl; Trait<T>::m(x) names the impl, so x fits like any argument.

## Edges
- refines -> dot-is-values
