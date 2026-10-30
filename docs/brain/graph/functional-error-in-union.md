---
kind: information
subjects: []
named-by: user
born: 2026-10-30
session: 442fb6d9-0e68-4a3c-a1b9-9ce48edcdf0a
---
# A functional error is returned in a union, -> T or E, and the caller matches over it; Unit may be one side

Besides `raise`, which breaks the stack, an error can be an ordinary value a function returns. Its return type is a union of the result and the errors.

```
record NoPath { from: Int, to: Int }

fn distance(g: Graph, src: Int, dst: Int) -> Int or NoPath {
  ...
  return NoPath { from: src, to: dst }
}

fn hops(g: Graph) -> Int {
  match distance(g, 1, 6) {
  | n: Int => n
  | NoPath => 0
  }
}
```

An arm matches a side by its type. When the matched expression has no name, `n: Int` binds the value. When it already has one, the type alone is enough, and inside the arm the name is that side:

```
let r = distance(g, 1, 6)
match r {
| Int => r          // r is the Int here
| NoPath => 0
}
```

When there is no result besides the error, Unit is the other side:

```
record DiskFull { needed: Int }

fn save(x: Int) effect Disk -> Unit or DiskFull { ... }

fn keep(x: Int) effect Disk -> Int {
  match save(x) {
  | Unit => 1
  | DiskFull => 0
  }
}
```

The union is closed, so the match has no `_` arm, and the caller cannot forget a case. This route is for functional errors, the ones that are part of what the function answers. `raise` is only for when the stack must break.

## Why
In the user's words: "We only raise when we want to break the stack." An error that is part of the answer belongs in the answer, where the caller has to look at it.

## Edges
- refines -> unions-over-records
- part-of -> no-runtime-raise
