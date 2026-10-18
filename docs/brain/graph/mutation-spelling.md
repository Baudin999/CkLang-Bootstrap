---
kind: decision
phase: concept
subjects: [mutation-and-lists, syntax]
named-by: user
born: 2026-10-09
session: e8581384-c805-489c-9cb3-e14fa5d98c22
---
# Mutation is spelled mut x with 3, never x with mut 3

Mutation is written mut target with value: mut xs[i] with v, mut z with f(x). Never target with mut value.

## Why
Mutation is explicit, not feared: CkLang is not a pure functional language.

## Edges
- refines -> mutation-is-safe
- built -> commit:79313b7f
- built -> commit:d8676b67
