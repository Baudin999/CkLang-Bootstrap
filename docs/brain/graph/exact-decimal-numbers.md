---
kind: information
subjects: []
named-by: user
born: 2026-10-29
---
# CkLang's own fractional number is an exact fixed-point decimal; IEEE floats are a separate type for ML and science

A fractional number in CkLang is exact: a fixed-point decimal with a declared number of places, such as `Decimal<2>`. `0.1` is exactly one tenth. Money, lengths and coordinates build on it. It is held as an i64 counting units of 10^-N, so `Decimal<2>` holds 12.34 as 1234. No rule caps N: a value whose units pass the i64 is refused by the fit check integers already have, so a literal like 1.0 in a `Decimal<19>`, 10^19 units, does not compile.

A fractional literal is a decimal: `0.15` is a `Decimal<2>` and `2.` a `Decimal<0>`. In an `f64` or `f32` slot it is that float.

The operators live where the integers' do, in Prelude impls over the leaf inside. `+` and `-` keep the places. `*` adds them, because the exact product needs them:

```
let rate: Decimal<2> = 0.15
let price: Decimal<2> = 19.99
let raw = rate * price          // Decimal<4>: 2.9985, nothing lost
let total = price * 3           // Decimal<2> * Int stays Decimal<2>
```

A step that loses places is spelled, as every lossy conversion is: `truncate()`, `round()`. Decimal has no `/` operator: a quotient is rarely exact, so division is a named function that says how it rounds.

IEEE floats exist as their own types, `f32` and `f64`, for ML and science, where rounding on every operation is part of what the type means and never a surprise. A decimal never becomes a float, or a float a decimal, without a named conversion.

## Why
Law 4 says nothing is lossy, and an IEEE float cannot hold 0.1 and rounds on every operation. The user agreed this "matches exactly" how they see it: exact decimals as the language's number, floats for the work that wants them. `Decimal<2> * Decimal<2>` staying `Decimal<2>` would turn 0.05 * 0.05 into 0.00, a rounding the compiler chose on its own; the user weighed significance in science against that and followed the exact product. One i64 word keeps a decimal's overflow inside the proofs integers already have.

## Edges
- refines -> lossy-is-named
