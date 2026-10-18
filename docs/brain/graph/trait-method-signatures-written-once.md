---
kind: information
subjects: [traits-and-guards, compiler-pipeline]
named-by: agent
born: 2026-10-14
---
# Trait and impl methods get signatures written by the one Signature step

## Why
Impl matching, roster and dispatch resolved them separately.

## Edges
- part-of -> hir-checker-replaces-ast
