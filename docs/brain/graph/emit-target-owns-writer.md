---
kind: decision
phase: idea
subjects: [compiler-pipeline]
named-by: claude
born: 2026-10-07
session: e12ec965-c196-4fd4-8571-17e3f73359b3
---
# EmitTarget owns the writer and builds Addresses from it: one writer; emitters read target.Writer and target.Addresses, no copied fields

## Edges
- built -> commit:a4d663c9
