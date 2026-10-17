---
kind: decision
phase: idea
subjects: [syntax, types-and-generics]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# We put type arguments on the name, Floor::iadd<i8>(a, b), like Double<Int>::twice; ::<T> stays purely coercion

## Edges
- refines -> generic-path-syntax
- built -> commit:8ca1d38c
