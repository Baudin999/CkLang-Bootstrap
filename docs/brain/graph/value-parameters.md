---
kind: decision
phase: concept
subjects: [types-and-generics]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# N in fn greet<N>(name: String<N>) is a value parameter, as T is a type parameter

## Why
Then greet(short) works for any String size.

## Edges
- refines -> size-is-type
- refines -> losing-information
