---
kind: decision
phase: concrete
subjects: [calls-and-lambdas]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# Closures are allowed: a lambda reads its surrounding scope read-only by place

## Why
Wrapping specializes the callee, so no closure object exists.

## Edges
- part-of -> lambda-syntax
- built -> commit:eed20c2f
- built -> commit:40443ebe
- built -> commit:f421a967
- built -> commit:6371fc76
