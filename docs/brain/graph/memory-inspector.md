---
kind: information
subjects: []
named-by: user
born: 2026-10-28
session: 6c088734-6d0b-4477-bf93-f49e7feb37a3
---
# An inspector checks the real running program's real memory against the layout a cktest writes down

A cktest states the expected memory: sizes, offsets and where every value lives, written by its author from the language rules, never copied from the compiler's output. When the test runs, an inspector reads the memory of the real compiled program as it runs and compares it with what the cktest says. A difference fails the test, however sure the compiler's own report is. Today's `memory` lines compare against `ckc memory`, the compiler's account of itself, which is not verification.

## Why
In the user's words: "keeping things byte identical assumes correctness. I am highly doubtful of correctness. What I want is verification." And: "the check needs to run the real running program's real memory! This means we need an inspector." A compiler that checks its own report grades its own homework: a wrong layout copied into a test passes forever.

## Edges
- implements -> compiler-is-our-guide
- refines -> memory-shows-every-slot
- part-of -> cktest-format
