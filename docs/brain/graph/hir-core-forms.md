---
kind: information
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-10
---
# HIR desugars every loop to one HirLoop, a list comprehension to HirCollect, and and/or to HirIf; append is a list call

HIR keeps few core forms. Every `for` becomes one `HirLoop`. A list comprehension, `[for n in l if c => v]`, becomes a
`HirCollect`, which builds its own filtered body: its loop runs `if c` and adds each `v` to the list it builds.
`a and b` and `a or b` become `HirIf`. `append` is a list method whose region writes its receiver, so HIR has no append
form of its own.

## Why
Lowering already has these shapes, and an append that answers `Unit or CollectionFull` is an ordinary call.

## Edges
- part-of -> ckc-hir-layer
- refines -> hir-if-fixity-collect-filter
