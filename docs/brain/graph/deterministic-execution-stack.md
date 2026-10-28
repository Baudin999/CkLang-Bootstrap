---
kind: information
subjects: []
named-by: user
born: 2026-10-28
session: 6c088734-6d0b-4477-bf93-f49e7feb37a3
---
# No parameter limits: code runs in valid verticals on a real deterministic execution stack

A call passes as many arguments as it declares: what the registers cannot hold goes on the stack, as the calling convention says. The stack is deterministic: every frame's size is known at compile time, and so is the deepest call chain, so the compiler knows how much stack a program needs and a program cannot overflow it. A refusal because the emitter lacks a path, like E0790 for more words than the registers hold, is an unfinished compiler, not a rule. Whether a function takes too much is judged by design measures such as control coupling and LCOM4, never by a count.

## Why
In the user's words: "I don't believe in parameter limits. I believe in things like control coupling and LCOM4." And: "when we execute code, we do this in valid verticals, this means we need a real deterministic execution stack." The parameter limit existed only because the emitter could not pass arguments on the stack.

## Edges
- refines -> ckc-calling-convention
- refines -> ckc-mir-frames
- part-of -> arch-rules-in-compiler
