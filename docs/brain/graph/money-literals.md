---
kind: information
subjects: [syntax, types-and-generics]
named-by: user
born: 2026-12-09
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# Money's literal is its currency's marker glued in front: $12.99 is a Money<currency: USD, places: 2>, EUR23.44 a Money<currency: EUR, places: 2>

Money carries its currency and its places as value parameters, as the type-update node lays out:
`record Money<currency: Currency, places: Size>` over `data Currency { | USD | EUR }`. A currency claims its marker,
glued in front of the body with no space, as every literal is: `$12.99` and `EUR23.44`. The body's places become the
literal's `places`. `$12 + EUR5` is refused, because the two are different types. The only way across is a conversion
between domains, which takes a rate; no rate is built in. A rate names both currencies, `Rate<from: USD, to: EUR,
places: 4>`, so `price.convert(rate)` takes its target currency from the rate, keeps every digit as
`Money<currency: EUR, places: p + r>`, and a rate from another currency is a type error.

## Why
A literal never holds a space, and the currency in the type makes adding two currencies a type error, not a runtime
check; "not \"USD\" but a type".

## Edges
- part-of -> literal-claims
- relates-to -> convert-between-domains
- relates-to -> literal-claims-one-dfa
- relates-to -> type-update-and-cut
- relates-to -> literal-coerced-through-its-door
