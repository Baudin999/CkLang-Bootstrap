---
kind: information
subjects: [types-and-generics, mutation-and-lists]
named-by: user
born: 2026-12-08
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# A string literal with no slot to fill is exactly as long as it is, so name ++ " hello" is a String<n + 6>

Where a string literal fills a slot, it takes the slot's bound. Where nothing gives it one, as an operand of `++`, it is a
string of its own length:

```
fn greet(name: String<n>) -> String<n + 6> {
    name ++ " hello"      // " hello" is a String<6>
}
```

Sizes do not round up to powers of two; that idea waits.

## Why
The user agreed: "No, that should be allowed. I used to have this idea that it jumped in powers of 2 ... But what you
wrote makes sense." Size arithmetic makes the exact length the honest answer.

## Edges
- refines -> literal-slot-bound-ruled
- refines -> think-in-slices
- refines -> size-arithmetic-semiring
