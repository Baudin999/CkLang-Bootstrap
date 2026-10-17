---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-16
---
# MIR carries MirFunctionName and tolir spells assembly symbols

## Why
Mangling is an assembly concern and mir names only foundation.

## Edges
- built -> commit:5e5ba0d1
- part-of -> ckc-four-representations
