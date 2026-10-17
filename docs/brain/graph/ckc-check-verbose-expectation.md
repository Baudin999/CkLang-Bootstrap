---
kind: decision
phase: concrete
subjects: [tooling-and-tests]
named-by: agent
born: 2026-10-10
---
# A check --verbose cktest line pins a refusal's help

## Why
The plain check output never shows the help.

## Edges
- built -> commit:da3d98b9
