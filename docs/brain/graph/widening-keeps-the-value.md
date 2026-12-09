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
no type by name. The impl names the part that widens in its head: the part it leaves open is the one that widens, so no name is forced
on every type. The trait names no part:

```
trait Widen<T> {
    fn widen<q>(x: T) -> T            // T with the part its impl leaves open set to q
}

impl<p: Size> Widen<Decimal<places: p>> {
    fn widen<q: Size>(x: Decimal<places: p>) where q >= p and q - p <= 18 -> Decimal<places: q> { ... }
}

impl<p: u8> Widen<Reading<precision: p>> {
    fn widen<q: u8>(x: Reading<precision: p>) -> Reading<precision: q> { ... }
}
```

The compiler checks that an impl's result differs from its input only in the part its head leaves open, and `q` has
that part's kind. A value parameter of any kind and any name can widen this way. A type that does not implement `Widen`
does not widen in a number its parts do not hold.

Where a widening keeps only some values, the impl says so with a bound on its value parameters in its `where`, which stands before the result type as every `where` does, and the
compiler checks it when the conversion is written, without running anything and without knowing the value: `Decimal<0>`
into `Decimal<20>` is refused because `q - p <= 18` fails, and `Decimal<3>` into `Decimal<2>` because `q >= p` fails.
The refusal names the bound at the user's line.

## Why
In the user's words: "same value, diffent memory shape or encoding." `Decimal<1>` and `Decimal<3>` have the same shape,
so a widening that only asked about shape would copy 15 across and read it as 0.015. Letting the type say its encoding
replaces the compiler's one special case for `Decimal`. The impl names the part, not the trait, because a
trait that named `places` would let only a type whose part is called `places` widen; the user chose this over making
every such part be called `places`. A bound states the loss in the type, readable at a glance, where running the
body would catch only a known value and speak of the stdlib's own arithmetic.

## Edges
- refines -> lossy-is-named
- refines -> exact-decimal-numbers
- refines -> trait-fields-are-value-parameters
- refines -> newtype-gets-representation-impls
