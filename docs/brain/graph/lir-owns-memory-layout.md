---
kind: information
subjects: [compiler-pipeline, memory-layout]
named-by: user
born: 2026-12-07
session: b3a2dfd8-8edb-4e20-bd50-d138c4a8d989
---
# LIR owns a function's frame and turns the program into its real memory layout, which is what ckc memory reports

`layout/` owns what a type is in memory: its size, alignment, field offsets and strides. A function's frame is not a
type: it depends on which values live in registers and which in slots, so it is known only after LIR has selected
instructions and allocated registers. LIR is the step that turns the program into its actual memory layout, frames
included, and `ckc memory` reports exactly that layout, from the same pipeline that emits the binary, after every MIR
pass and proof has run. Inlining is a MIR pass, like every optimisation.

## Why
In the user's words: "there's a step in the pipeline, maybe the LIR, which transforms to the actual memory layout. This
memory layout is what ckc memory should report. It's also which owns the function's frames (without them, we can never
know the memory). Inlining things is something for a MIR."

## Edges
- refines -> deterministic-execution-stack
