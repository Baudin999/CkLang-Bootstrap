---
kind: decision
phase: idea
subjects: [data-and-patterns, memory-layout]
named-by: claude
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# A data value is stored inline: a tag first, the smallest unsigned integer that counts its variants, then the largest variant at the widest alignment

## Edges
- refines -> runtime-tag-only
- refines -> inline-every-aggregate
- built -> commit:0ea89fcc
