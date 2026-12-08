---
kind: information
subjects: [types-and-generics, data-and-patterns]
named-by: user
born: 2026-12-08
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# A union over a type parameter is a flat ad hoc data type

A union over a type parameter, `T or CollectionFull`, is written wherever a type stands. At each instantiation it is an
ad hoc data type with one variant per side, and it is flat: when `T is Int or NoPath`, `T or CollectionFull` is
`Int or NoPath or CollectionFull`, three sides. The rules of a data type hold for it, so a type on two sides is
refused at the instantiation, as `data Color { | Red | Green | Red }` is refused. The two sides are never collapsed
into one.

```
trait Checklist<T> {
    fn add(tasks: T, entry: Entry) -> T or CollectionFull
}
```

## Why
In the user's words: "we desugar that `T or CollectionFull` to a sum type (DU) but an ad hoc one", and "of course we
refuse" a `T is CollectionFull`: with one type on both sides, a match over the answer of `add` could no longer tell
success from failure. The user agreed on flat ("flat, agreed") because ckc already lays a union out as a set of tagged
sides: `Int or NoPath` coerced into `Int or NoPath or Bool` gives each side its own tag in the larger union, and a
nested union would need a second match and a second layout model.

## Edges
- refines -> functional-error-in-union
- refines -> data-is-union-of-records
- part-of -> generic-data-at-t-everywhere
