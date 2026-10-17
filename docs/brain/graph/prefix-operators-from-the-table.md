---
kind: decision
phase: concrete
subjects: [syntax, compiler-pipeline]
named-by: agent
born: 2026-10-08
---
# Prefix and infix operators share one table keyed by glyph and fixity and one VisitOperator

## Why
A second map or visitor would implement operators twice.

## Edges
- built -> commit:d899c84b
- serves -> two-operator-sets
