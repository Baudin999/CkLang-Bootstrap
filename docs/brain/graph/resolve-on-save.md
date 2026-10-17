---
kind: decision
phase: idea
subjects: [types-and-generics, tooling-and-tests]
named-by: user
born: 2026-10-09
session: e8581384-c805-489c-9cb3-e14fa5d98c22
---
# On save the compiler writes resolved types into the source: let n = 12 becomes let n: Int = 12, Int being word sized

## Edges
- refines -> node-roundtrip
