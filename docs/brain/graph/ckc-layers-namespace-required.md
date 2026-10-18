---
kind: information
subjects: [compiler-pipeline, tooling-and-tests]
named-by: agent
born: 2026-10-16
---
# check-layers refuses a compiler file with no namespace

## Why
Its types would be global to every layer.

## Edges
- part-of -> ckc-stage-input-layering
