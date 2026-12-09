---
kind: information
subjects: [tooling-and-tests]
named-by: user
born: 2026-12-09
session: 4040f9c0-16bd-47e8-94d1-29adb8832f0d
---
# ckc assembly prints the assembly build links, whole or one function's

`ckc assembly <project>` prints the program's x86 assembly; `ckc assembly <project> <fn>` prints only that function's.
It is the text `build` links, from the one emit call, without the crt. A name the binary holds no code for, a record,
an inlined function or one no run from main reaches, is an error in the sink.

## Why
What you read is what runs. A prettified copy or a second emitter could disagree with the binary.

## Edges
- part-of -> cli-three-verbs
- relates-to -> ckc-flow-verb
