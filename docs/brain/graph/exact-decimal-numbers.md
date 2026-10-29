---
kind: information
subjects: []
named-by: user
born: 2026-10-29
---
# CkLang's own fractional number is an exact fixed-point decimal; IEEE floats are a separate type for ML and science

A fractional number in CkLang is exact: a fixed-point decimal with a declared number of places, such as `Decimal<2>`. `0.1` is exactly one tenth. Money, lengths and coordinates build on it. A step that loses information is spelled, as every lossy conversion is: `round()`, `truncate()`.

IEEE floats exist as their own types, `f32` and `f64`, for ML and science, where rounding on every operation is part of what the type means and never a surprise. A decimal never becomes a float, or a float a decimal, without a named conversion.

## Why
Law 4 says nothing is lossy, and an IEEE float cannot hold 0.1 and rounds on every operation. The user agreed this "matches exactly" how they see it: exact decimals as the language's number, floats for the work that wants them. It follows the existing rule that coercion `::<T>` is lossless and a lossy conversion is a named function saying how information is lost.

## Edges
- refines -> lossy-is-named
