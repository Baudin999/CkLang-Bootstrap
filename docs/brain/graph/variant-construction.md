---
kind: decision
phase: idea
subjects: [data-and-patterns]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# We construct a variant through its type: Option<Int>::Some(5) as one-value shorthand, ManyOption<Foo, Bar>::Some { a: x, b: y, c: 3 } as explicit record

## Edges
- part-of -> unions-over-records
- built -> commit:c96ba4a6
