---
kind: idea
subjects: [calls-and-lambdas, types-and-generics]
named-by: agent
born: 2026-10-07
---
# A Fn type stands only at a parameter, a lambda's included; a let, field, list element or result of Fn type is refused

A lambda's parameter is a function parameter: `use(g => g(2))` against `h: Fn(Fn(Int) -> Int) -> Int` is allowed,
and the lambda takes one instance per Fn it receives.

## Why
A Fn at a parameter is passed straight into a call and never stored, so no closure object exists. That holds for a
lambda's parameter as much as for a named function's.

## Edges
- part-of -> lambdas-not-stored
