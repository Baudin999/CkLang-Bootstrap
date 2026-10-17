---
kind: decision
phase: concrete
subjects: [data-and-patterns, compiler-pipeline]
named-by: agent
born: 2026-10-17
---
# MatchTranslation tests every arm but the last

## Why
The checker proves matches complete and refuses arms after a catch-all.

## Edges
- built -> commit:a7b50601
- part-of -> ckc-four-representations
- built -> commit:6e31a68c
