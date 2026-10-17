---
kind: decision
phase: concrete
subjects: [mutation-and-lists]
named-by: agent
born: 2026-10-17
---
# A string literal lowers through the list literal's one Fill

## Why
The checker types String<N> as List<byte, N> and decodes its bytes.

## Edges
- built -> commit:31c956ff
- part-of -> ckc-four-representations
- refines -> string-is-list
