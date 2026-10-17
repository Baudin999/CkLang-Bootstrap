---
kind: decision
phase: concrete
subjects: [tooling-and-tests]
named-by: user
born: 2026-10-06
session: 9b64293f-2c3c-4f11-93d1-341034c75201
---
# ckc run always reports build time, run duration, exit code and errors

## Why
A slowdown nobody sees on every run goes unnoticed.

## Edges
- part-of -> cli-three-verbs
- built -> commit:b3922c73
