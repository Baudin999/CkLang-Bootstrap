---
kind: decision
phase: idea
subjects: []
named-by: user
born: 2026-10-17
session: f258f538-01d7-449d-807b-beab3dd7acc1
---
# We read an unwritten slot as zeroed memory of its type: 0 for Int, an empty Person; len is the highest written slot plus one

## Edges
- refines -> write-anywhere-in-bounds
- built -> commit:a40c0e69
- built -> commit:6a087db2
