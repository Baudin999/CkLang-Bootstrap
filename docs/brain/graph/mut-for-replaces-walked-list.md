---
kind: idea
subjects: [mutation-and-lists, loops]
named-by: user
born: 2026-10-17
session: f258f538-01d7-449d-807b-beab3dd7acc1
---
# A for visits exactly the slots filled when it started; only a mut for's element changes the list it walks

A loop's visits are fixed on entry: the slots whose occupancy bit is set when the `for` starts, at most the list's
capacity. Nothing the body does changes that count. A loop never appends to, removes from, splits or replaces the
list it walks.

A plain `for` is a reader. The list it walks is read-only inside its body:

```
let mut xs: List<Int, 8> = [1, 2]
let mut total: Int = 0
for n in xs {
    mut total with total + n      // fine: total is not the walked list
    mut xs[3] with 9              // refused: a plain for may not write xs; use mut for
}
```

A `mut for` changes the list it walks only through its element: it writes the element in place or replaces it whole.
Squaring a list in place needs no index; `for (n, i) in l` gives the index for reading:

```
let mut l: List<Int, 4> = [1, 2, 3]
mut for n in l {
    n = n * n                     // fine: l becomes [1, 4, 9]
    l = [5, 6]                    // refused: a mut for changes l only through n
    l = l ++ [4]                  // refused: never append to the walked list
}
mut l with [5, 6]                 // a whole replacement comes after the loop, as its own step
```

## Why
In a provable, deterministic language the proofs must know how often a loop runs from the list alone, not by
reasoning about everything its body writes. A reader must not change what it reads, and a body that feeds its own loop
is iteration through a side door, so the glance at `for n in xs` would lie. Replacing the walked list inside a
`mut for` would leave the loop either changing its count or visiting a slot that is now empty, so it is refused.

## Edges
- refines -> mut-for-region
- refines -> no-append-to-iterated
- refines -> mut-for-element-in-place
- refines -> list-model
