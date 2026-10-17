---
kind: decision
phase: concrete
subjects: [traits-and-guards]
named-by: agent
born: 2026-10-14
---
# Impl type parameters and trait arguments are separate steps

## Why
A refused trait argument must leave the methods read.

## Edges
- built -> commit:533a176b
- part-of -> impl-type-parameters-one-identity
