---
kind: idea
subjects: [mutation-and-lists]
named-by: claude
born: 2026-10-17
session: f258f538-01d7-449d-807b-beab3dd7acc1
---
# A local declared inside mut p { } may be written there, but the region must write p itself

The limit to `p` binds only names from outside the region: a local declared inside may be written freely. Writing
such locals alone does not count as the region's change, so a `mut p { }` that never writes `p` or a path of `p` is
refused:

```
let mut p: Point = Point { x: 1, y: 2 }
mut p {
    let mut sum: Int = 0
    sum = p.x + p.y              // fine, but alone the region is refused: it never writes p
    p.x = sum                    // this write makes it a region of p
}
```

## Edges
- refines -> multi-field-update
- refines -> imperative-regions
- refines -> unused-mut-refused
