---
kind: idea
subjects: [ide, goals-and-principles]
named-by: user
born: 2026-12-08
session: b946faf9-7b0e-4510-80ef-dad4698fcba8
---
# The IDE shows memory, assembly, call chains, effects and boundaries, and highlights code by call chain, not keyword

In the user's words: "I will show: memory, assembly. I will show: call chain, effect and boundaries. My syntax
highlighting will be based on call chains, not keywords."

The editor shows what the compiler knows about the code, not what words it is made of: the memory of each value, the
assembly a function becomes, the call chain it sits in, the effects it reaches and the boundaries it crosses.
Highlighting colours code by its call chain instead of by keyword, so the reader sees what the code does, not its
syntax.

## Edges
- relates-to -> personal:three-layer-language
- relates-to -> ckc-memory
- relates-to -> ai-from-day-one
