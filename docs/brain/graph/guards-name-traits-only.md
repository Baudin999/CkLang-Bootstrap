---
kind: information
subjects: [traits-and-guards, types-and-generics]
named-by: user
born: 2026-11-01
session: 8071f139-2139-47cc-a826-c40af784238e
---
# A guard names traits only; a function over a data type or a list writes the type out, Option<U> or List<U, size: n>

`where T is Area` is a guard: it asks for any type that holds the trait. A guard never names a data type or `List`: `fn kind<T>(o: T) where T is Option` and `where T is List` are refused, and the help points to the written form, `fn kind<U>(o: Option<U>)` or `fn count<U>(xs: List<U, size: n>)`. The written form keeps the structure in the signature, so a match on `o` is an ordinary closed data match and a list's capacity is a value parameter the instance pins.

## Why
In the user's words: "we cannot 'take any old list' that would invite problems". A guard that names a data type hides the structure `Option<U>` writes out and needs a type arm to get it back; for a list it also hides the capacity, which is part of the type. "That's why we have traits."

## Edges
- refines -> no-wildcard-over-closed-type
- refines -> match-tests-type
