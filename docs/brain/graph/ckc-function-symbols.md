---
kind: decision
phase: concrete
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-16
---
# Functions are named ck_Module.fn and ck_Module.implK.method

## Why
No identifier holds a dot so symbols never collide.

## Edges
- built -> commit:0f263c65
- part-of -> ckc-four-representations
