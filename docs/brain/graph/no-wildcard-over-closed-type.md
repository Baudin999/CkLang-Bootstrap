---
kind: information
subjects: []
named-by: user
born: 2026-10-28
session: 6c088734-6d0b-4477-bf93-f49e7feb37a3
---
# Zero wildcards only when the type is closed: a match over a closed data type allows no _ arm, a match over Int may

A closed type lists every case it can be. A match over it names each case, and a `_` arm is refused:

```
data Color { | Red | Blue }      // closed: Red and Blue are every Color there is

fn name(c: Color) -> Int {
  match c {
    | Red  => 1
    | Blue => 2                  // every variant named: the match is complete
  }
}

fn refused(c: Color) -> Int {
  match c {
    | Red => 1
    | _   => 2                   // refused: `_` would stand for Blue, so write `| Blue =>`
  }
}
```

An open type has no full list of its values, so `_` is how a match says "everything else":

```
fn size(i: Int) -> Int {
  match i {
    | i > 10 => 1
    | _      => 2                // allowed: Int is open
  }
}
```

A missing variant is refused by naming it, never by recommending `_`.

## Why
A closed type lists every case, so a wildcard can only hide a case the compiler knows about; an open type has no full list, so _ is the honest way to say everything else.

## Edges
- refines -> number-match-completeness-later
