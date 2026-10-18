---
kind: idea
subjects: [data-and-patterns]
named-by: agent
born: 2026-10-08
---
# Only a parameter or a let without mut narrows on is; a let mut may change inside the block, so narrowing it is unsound

## Edges
- refines -> if-is-narrows
