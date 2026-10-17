---
kind: decision
phase: concept
subjects: [mutation-and-lists]
named-by: user
born: 2026-10-07
session: ab384fea-fc48-4840-b74b-d4abc9c5bf24
---
# Real applications need mutation; it is value based and safe

## Why
Without a heap mutation is never shared and concurrency goes through actor messages.

## Edges
- part-of -> imperative-regions
- refines -> no-heap
- refines -> share-through-actors
