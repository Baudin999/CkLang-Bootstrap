---
kind: information
subjects: []
named-by: user
born: 2026-10-31
session: 096efc56-1b92-4083-bff0-c7ca50e28435
---
# A dot after a number makes a decimal literal, unless a name follows it; then it is member access on the integer

A number followed by a dot is a fractional literal when the dot ends the number or digits follow it: `2.` is the decimal 2 with no places, `0.15` the decimal with two. Without a slot it is a `Decimal` with as many places as digits written; in an `f64` or `f32` slot it is that float. When a name follows the dot, the dot is member access and the number stays an integer: `2.foo` calls `foo` on the Int 2, as `x.foo` does on any value.

## Why
The dot is for things on values, and a literal is a value like any other; reading `2.foo` as a fraction with a stray name after it would make the dot mean two things. A fraction is a decimal because the exact decimal is CkLang's own fractional number.

## Edges
