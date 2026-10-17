---
kind: decision
phase: concrete
subjects: [compiler-pipeline, mutation-and-lists]
named-by: agent
born: 2026-10-17
---
# StoredTranslation alone decides list or record by type

## Why
List and record translation hold each other's values and must not cycle.

## Edges
- built -> commit:f101de8c
- part-of -> ckc-four-representations
- built -> commit:ba59f050
