---
kind: decision
phase: idea
subjects: [types-and-generics]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# A float accepting an Int or String<32> accepting String<5> is a conversion, not inference: written ::<T>, legal only when lossless

## Edges
- refines -> losing-information
- refines -> turbofish-is-coercion
