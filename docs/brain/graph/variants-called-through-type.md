---
kind: decision
phase: concrete
subjects: [data-and-patterns]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# Variants are called through their type, Option<Int>::None or ManyOption<Foo, Bar>::None

## Why
Both None types must not collide; n1 is not n2.

## Edges
- part-of -> unions-over-records
- built -> commit:c96ba4a6
