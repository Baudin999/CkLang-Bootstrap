---
kind: information
subjects: [syntax, types-and-generics]
named-by: user
born: 2026-12-09
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# Distance and Time literals: 5km and 300m are one Distance, 03:12:12:1234 and 01h are one Time

All lengths are one type, `Distance`, and each marker scales into one base unit, so `5km + 300m` adds. A marker has
one owner: `m` is the metre, and minutes are `min`, beside `s` and `h`.

A `Time` is a moment in time; how it is used makes it a duration or a time of day. `03:12:12:1234` is hours, minutes,
seconds and ten-thousandths of a second, so a Time is exact to a tenth of a millisecond. `01h` is a Time too:

```
let moment: Time = 03:12:12:1234
let otherMoment: Time = moment + 01h
```

`:` is a glyph of the grammar, so the Time literal needs a claim that holds a pattern with several captures: the type
says what a `:` means inside its own literal.

## Why
One type per dimension keeps the units adding without conversion code, and one Time keeps a duration and a time of
day from splitting into two types that differ only in use.

## Edges
- part-of -> literal-claims
- relates-to -> literal-claims-one-dfa
- relates-to -> literal-coerced-through-its-door
