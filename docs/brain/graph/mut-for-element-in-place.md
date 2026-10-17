---
kind: decision
phase: idea
subjects: []
named-by: claude
born: 2026-10-17
session: f258f538-01d7-449d-807b-beab3dd7acc1
---
# We let a CkLang mut for write its element in place: mut for p in people, p.age = 3 changes people; a plain for copies

## Edges
- refines -> mut-for-region
- refines -> ckc-loop-copies-record-elements
- built -> commit:e3b7826d
- built -> commit:1a4f3f29
- built -> commit:a43fc32d
