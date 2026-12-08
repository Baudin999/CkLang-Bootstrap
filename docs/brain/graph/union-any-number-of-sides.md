---
kind: information
subjects: [types-and-generics, data-and-patterns]
named-by: user
born: 2026-12-08
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# A union has any number of sides, A or B or C or ..., and no rule about unions is written for two

A union is a flat list of sides of any length: `A or B`, `A or B or C`, `T or U or CollectionFull`. Any side may be a
type parameter, and a parameter that stands for a union flattens into it. Every rule about unions holds for every
side and every pair of sides: the checker, the lowering, the layout, a match's completeness and the refusal of one type
on two sides. Code never assumes two sides and special-cases more.

## Why
In the user's words: "When we say something like `A or B` and you create a union. You always seem to forget to
generalize, so I want that to work on `A or B or C or ....`"

## Edges
- refines -> union-is-flat-adhoc-data
- refines -> functional-error-in-union
