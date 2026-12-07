---
kind: information
subjects: [traits-and-guards, types-and-generics]
named-by: user
born: 2026-12-07
session: b3a2dfd8-8edb-4e20-bd50-d138c4a8d989
---
# A domain type with operations is a newtype with a trait

When a program's domain value has operations of its own, such as a game of life's grid with `place`, `next` and
`live_count`, it is a newtype, `newtype Grid = List<Bool, 64>`, and its operations are a trait implemented for it, so
the program reads `grid.next()`. A module holds no data: the domain lives in its newtypes and the traits they implement.
Every impl in CkLang is `impl Trait<Type>`, as `SquareRoot<T>` and `Rounding<T>` give `f64` its `sqrt()` and `round()`.
An alias carries no behaviour, because it is its target; it names a plain value only.

## Why
In the user's words: "modeling a domain is the hard part, that's why we do it. The reason modules do not contain data
is that you need to create a newtype and impl the traits."

## Edges
- refines -> alias-vs-newtype
- refines -> impl-only
- refines -> trait-impl-calls
