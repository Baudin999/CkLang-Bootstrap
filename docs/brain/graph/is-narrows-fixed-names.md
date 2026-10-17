---
kind: decision
phase: idea
subjects: [data-and-patterns]
named-by: agent
born: 2026-10-08
---
# Only a parameter or a let without mut narrows on is; a let mut may change inside the block, so narrowing it is unsound

## Edges
- built -> commit:d3636c0d
- refines -> if-is-narrows
