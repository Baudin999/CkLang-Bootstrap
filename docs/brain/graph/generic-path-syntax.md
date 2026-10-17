---
kind: decision
phase: concept
subjects: [types-and-generics, syntax]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# We write a generic type path as Double<Int>::twice(21)

## Why
Double::<Int> wrongly reads as a type Double given a generic.

## Edges
