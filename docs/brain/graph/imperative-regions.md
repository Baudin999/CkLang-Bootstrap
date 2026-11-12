---
kind: idea
subjects: [mutation-and-lists, syntax]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# A mut { } block is a free imperative region: inside it, you can do what you want

A bare `mut { }` is the fourth way to mutate in CkLang, beside `mut x with v`, the bound region `mut p { }` and
`mut for`. Inside it every `let mut` name in scope may be written, in any order and as often as needed, with `=` and
the compound operators:

```
let mut x: Int = 0
let mut y: Int = 12
mut {
    x = y
    y = 12
    x = x * 2
    y += 2
    y = y / 14
}
```

A name declared with plain `let` stays read-only inside the block; mutability still comes from `let mut`. `if` and
`for` are allowed inside it. A `mut { }` block that mutates nothing is refused, as a `let mut` that never changes is.

## Edges
- refines -> mutation-spelling
