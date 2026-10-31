---
kind: information
subjects: []
named-by: user
born: 2026-10-31
session: 096efc56-1b92-4083-bff0-c7ca50e28435
---
# A dot after a number ends a float literal, unless a name follows it; then it is member access on the integer

A number followed by a dot is a float literal when the dot ends the number: `2.` is the f64 2.0. When a name follows the dot, the dot is member access and the number stays an integer: `2.foo` calls `foo` on the Int 2, as `x.foo` does on any value.

## Why
The dot is for things on values, and a literal is a value like any other; reading `2.foo` as a float with a stray name after it would make the dot mean two things.

## Edges
