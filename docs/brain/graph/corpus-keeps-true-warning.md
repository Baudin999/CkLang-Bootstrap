---
kind: idea
subjects: [tooling-and-tests, overflow]
named-by: user
born: 2026-11-17
session: 9847a8b7-cf9b-4f50-aa22-5f505870721e
---
# A canonical program compiles clean: every arithmetic that may not fit says what it means, or is proven

A corpus program compiles with no warning. An arithmetic whose answer may not fit its type is spelled for what the
program means there, as arithmetic-spellings decides: `T::wrap(e)` where rolling over is the meaning, as in a hash or a
checksum; `T::clamp(e)` where saturating is the meaning, as in a gauge or a clock reading; `T::checked(e)` where the
program handles the bound as a value it matches; or a plain `a + b` the proofs prove. A spelling never hides a crash
the program would really have: it states what the program does at the edge, and cktests run that edge.

## Why
The user, running the game server and seeing its overflow warnings: "a canonical example should compile clean". The
corpus is the documentation of idiomatic CkLang, and a warning in it teaches that warnings are normal. Earlier the
corpus kept a true warning and tested both sides of the edge; now the program says at the edge what it means, so the
documentation stays true and clean.

## Edges
- refines -> corpus-rule
- refines -> arithmetic-spellings
- relates-to -> no-runtime-raise
