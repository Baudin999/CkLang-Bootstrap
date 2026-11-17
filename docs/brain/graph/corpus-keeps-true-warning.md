---
kind: idea
subjects: [tooling-and-tests, overflow]
named-by: user
born: 2026-11-17
session: 9847a8b7-cf9b-4f50-aa22-5f505870721e
---
# A corpus program keeps a true overflow warning, and cktests run it on both sides of the edge

A corpus program may carry an E0795 warning that is true, such as fib's `fib(n - 1) + fib(n - 2)` and `a + b`. Nothing hides it with wrap, clamp or checked arithmetic. Instead, cktests run the program on an input that fits and on one that passes the i64, and verify that the first returns its value and the second raises. For fib these are fib_linear(91) and fib_linear(92).

This holds while E0795 is a warning. Once it becomes an error, as no-runtime-raise and arithmetic-spellings decide, such a program no longer compiles, and the crash it shows today is refused instead.

## Why
The user: "We have that warning, and the app will crash if we go to far. We can test this." A true warning names what the program really does; hiding it to keep the corpus clean would make the documentation lie. The corpus gate only builds programs, so the run is verified where runs are verified, in cktests.

## Edges
- refines -> corpus-rule
- refines -> arithmetic-spellings
- relates-to -> no-runtime-raise
