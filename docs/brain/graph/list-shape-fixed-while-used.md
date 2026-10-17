---
kind: decision
phase: idea
subjects: []
named-by: user
born: 2026-10-17
session: f258f538-01d7-449d-807b-beab3dd7acc1
---
# We keep a CkLang list fixed size: a loop over it may not append, remove or split it, but may write any slot, moving len()

## Edges
- refines -> for-value-index
- refines -> mutation-spelling
- built -> commit:a40c0e69
- built -> commit:dd701a26
