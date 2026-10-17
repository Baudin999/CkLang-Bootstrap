---
kind: decision
phase: idea
subjects: [types-and-generics, mutation-and-lists]
named-by: claude
born: 2026-10-07
session: e12ec965-c196-4fd4-8571-17e3f73359b3
---
# Text is a fact of the type, a byte element; an alias name never changes behaviour, only printing; bytes that aren't text are a newtype

## Edges
- refines -> string-is-list
- refines -> alias-vs-newtype
- built -> commit:d3aad5bf
