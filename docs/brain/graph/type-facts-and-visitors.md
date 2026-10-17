---
kind: decision
phase: concrete
subjects: [types-and-generics, compiler-pipeline]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# A fact lives on its own type, no flags on the base; per-kind work goes through ICkTypeVisitor

## Why
Then a new kind breaks every visitor.

## Edges
- refines -> no-unreachable-arm
- built -> commit:a94f93f0
