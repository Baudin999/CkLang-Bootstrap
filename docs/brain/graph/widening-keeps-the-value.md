---
kind: information
subjects: [types-and-generics]
named-by: user
born: 2026-12-08
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# Widening keeps the value and may change its memory shape, its encoding or both; a type says its own encoding through Widen

A widening is a conversion where the value stays the same. To keep it the same, the compiler may have to change two
things:

| | memory shape | encoding |
|---|---|---|
| `String<3>` into `String<8>` | grows | the same bytes, more empty slots |
| `i32` into `i64` | grows | sign-extended |
| `Decimal<1>` into `Decimal<3>` | the same, one i64 | 15 becomes 1500 for 1.5 |

The shape is the compiler's to work out from the layout. The encoding of a number that no part of a type holds, such as
a `Decimal`'s places, is something only the type knows, so the type says it through a stdlib trait; the compiler knows
no type by name:

```
trait Widen<T> {
    fn widen<q>(x: T) -> T<places: q>      // q has the kind places has in T
}
```

A value parameter of any kind can widen this way, not only a size. A type that does not implement `Widen` does not widen
in a number its parts do not hold.

## Why
In the user's words: "same value, diffent memory shape or encoding." `Decimal<1>` and `Decimal<3>` have the same shape,
so a widening that only asked about shape would copy 15 across and read it as 0.015. Letting the type say its encoding
replaces the compiler's one special case for `Decimal`.

## Edges
- refines -> lossy-is-named
- refines -> exact-decimal-numbers
- refines -> trait-fields-are-value-parameters
