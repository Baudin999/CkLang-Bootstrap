---
kind: idea
subjects: [proofs-and-safety, arithmetic]
named-by: user
born: 2026-11-12
session: a5966d0e-bdf1-4948-b147-06e6c7e3b126
---
# Arithmetic that may not fit is spelled i32::checked(a + b), i32::wrap(a + b) or i32::clamp(a + b); a plain a + b is proven

Four spellings, each saying a different thing about a sum, difference, product, negation, quotient or shift whose answer may not fit its type:

```
i32::checked(a + b)      // answers i32 or IntegerBound: the error is a value the caller matches
i32::wrap(a + b)         // I want the wrap: hashes, counters that roll over
i32::clamp(a + b)        // I want the clamp: samples, gauges
a + b                    // it fits: proven here, or later required of my callers
```

Inside each named function `a + b` is the exact answer, and the name says what happens when it does not fit the type. The signature never turns `+` into an early return: `fn add(a: i32, b: i32) -> i32 or IntegerBound { a + b }` was rejected, because the line would hide where the error comes from. The error type is the stdlib's `IntegerBound` with Overflow, ShiftPastWidth and DivideByZero, one type for every program, not one each program declares. `checked` comes first; `wrap` and `clamp` follow in the same shape.

A plain `a + b` that crashes when it overflows, with a hover saying so, was rejected too: that is today's warning moved somewhere quieter, and it breaks no-runtime-raise.

## Edges
- part-of -> formal-proofs
- refines -> no-runtime-raise
- refines -> lossy-is-named
