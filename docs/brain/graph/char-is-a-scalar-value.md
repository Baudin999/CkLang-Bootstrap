---
kind: information
subjects: []
named-by: user
born: 2026-10-31
session: 096efc56-1b92-4083-bff0-c7ca50e28435
---
# A Char holds one Unicode scalar value, 0 to U+10FFFF without the surrogates, and the proofs know that range

A Char is stored in its Floor leaf, a u32, but its values are the Unicode scalar values: 0 to U+D7FF and U+E000 to U+10FFFF. The proofs know a Char lies from 0 to U+10FFFF, so `c::<i32>` is proven and needs no test, while `c::<u8>` narrows only after a test such as `c < 'Ā'`.

## Why
A char literal already means one scalar value, so what the proofs know of a Char should match what a Char can be; holding it to the full u32 would refuse narrowings that can never lose anything.

## Edges
