---
kind: information
subjects: []
named-by: user
born: 2026-10-28
session: 6c088734-6d0b-4477-bf93-f49e7feb37a3
---
# Zero wildcards only when the type is closed: a match over a closed data type allows no _ arm, a match over Int may

In the user's words:

```
data Color { Red, Blue } // this is closed.
// if we match over a color we do not allow wildcards

let i: Int = 12;
match i {
  | i > 10 => ...
  | _ => ...
}
```

A match over the instances of a type guard, like a generic function `where T is Option` matching on `T`, is closed too: each instance is checked with one concrete type, and that type lists all its cases.

## Why
A closed type lists every case, so a wildcard can only hide a case the compiler knows about; an open type has no full list, so _ is the honest way to say everything else.

## Edges
- refines -> number-match-completeness-later
