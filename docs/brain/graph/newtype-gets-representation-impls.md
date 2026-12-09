---
kind: information
subjects: [types-and-generics, traits-and-guards]
named-by: user
born: 2026-12-09
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# A newtype gets its representation's impls, answering in its own name, and its own impl wins

A newtype has every impl its representation has, read at the newtype: `newtype Name = String<8>` has `len` and `cut`,
and a newtype over `Decimal` widens through `Decimal`'s `widen`. The inherited impl answers in the newtype's name, not
the representation's:

```
newtype Meters = i64
let a: Meters = ...
a + a          // Meters, through i64's Add
a + 3          // refused: Meters is not i64
a * a          // Meters too
```

Where the newtype declares an impl of the same trait itself, its own impl wins, so a package that cares writes
`impl Mul<Meters, Meters, SquareMeters>`. A newtype stays distinct from its representation: a value of one is never
the other.

## Why
In the user's words: "of course newtype gets its representation's impls. That's logical right?" A newtype keeps its
representation's behaviour and only refuses to be mixed with it; its own impl is how a domain says more.

## Edges
- refines -> alias-vs-newtype
- refines -> domain-type-newtype-trait
- refines -> impl-only
- refines -> widening-keeps-the-value
