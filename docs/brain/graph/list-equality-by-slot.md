---
kind: information
subjects: []
named-by: user
born: 2026-11-01
session: d354d9c6-9c20-4dce-9928-4d401de1118e
---
# Two lists are equal when the same slots are filled and each filled slot holds an equal value

```
let a: List<Int, 4> = [1, 2];          // [1, 2, _, _]
let mut b: List<Int, 4> = [1, 9, 2];   // [1, 9, 2, _]
mut b with b.clear(1);                 // [1, _, 2, _]
a == b                                 // false: slot 1 is filled in a, a hole in b
```

A hole is a position, not nothing: `a[1]` is `Some(2)` while `b[1]` is `None`, so code that reads by index sees two different lists. Equality compares the occupancy bits and the values in the filled slots; what lies in a cleared slot never counts. Strings, being lists of bytes, compare the same way.

## Why
The user: "of course those 2 lists are not equal", on `[1, _, 2, _]` against `[1, 2, _, _]`. Two lists that answer differently to the same `xs[i]` cannot be equal.

## Edges
