---
kind: decision
phase: idea
subjects: [types-and-generics]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# We keep coercion ::<T> lossless; a lossy conversion is a named function saying how information is lost: f.truncate(), f.round(), s.slice(0, 5)

## Edges
- refines -> conversions-not-inference
- refines -> losing-information
