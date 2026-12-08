---
kind: information
subjects: [proofs-and-safety, traits-and-guards]
named-by: user
born: 2026-12-08
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# An error is a type with impl Error, and Error asks for a hint

A type is an error only through an impl of the stdlib's `Error` trait, and the trait asks for one thing: a hint, the
text a person reads about what went wrong.

```
record CollectionFull { free: Int, needed: Int }

impl Error<CollectionFull> {
   fn hint(e: CollectionFull) -> String = ...
}
```

`CollectionFull` now has its hint. The stdlib's own error types, such as `IntegerBound`, become errors the same way.

## Why
The user's words: "As long as CollectionFull impl Error, so that it's an actual Error", and "error needs a hint". A
type gets a trait only through an impl, so being an error is an impl too.

## Edges
- refines -> functional-error-in-union
- part-of -> impl-only
