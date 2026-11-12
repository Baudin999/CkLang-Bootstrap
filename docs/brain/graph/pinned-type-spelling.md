---
kind: information
subjects: [types-and-generics, calls-and-lambdas]
named-by: claude
born: 2026-11-12
session: efcb796f-9ea2-4acc-a27a-8e673d77c924
---
# A type a call pins to a type parameter is spelled by what it is; a written alias keeps the alias

In `fn apply<T>(f: Fn(T) -> T, x: T)` called as `apply(n => n * k, 5)`, T is pinned to `i64`: the instance's `x`,
the lambda's `n` that takes T from its slot, and a pattern binding of a T field, `Some(v)`, all print `i64`. A slot
the code writes as `Int`, `let z: Int` or `(n: Int) =>`, keeps `Int`, and a refusal names a type the user wrote as
the user wrote it. A generic data type has one spelling for its fields and its layout entry, `Option<i64>`, whatever
order its spellings are met in.

## Why
The user decided that a type is spelled by what it is. A pinned type was never written at that slot, so the alias
says nothing there, while a written alias is what the user chose to read. One spelling per data type keeps the
output independent of the order the source names it in.

## Edges
- refines -> generics-is
- part-of -> lambda-params-from-slot
