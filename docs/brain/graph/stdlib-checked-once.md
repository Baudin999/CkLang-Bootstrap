---
kind: information
subjects: [compiler-pipeline, stdlib, tooling-and-tests]
named-by: user
born: 2026-12-09
session: 4d68dd75-a968-459e-a7d9-41591f9b2938
---
# We cache the checked stdlib instead of checking it on every compile

The stdlib is lowered, resolved and checked once and the result is cached; a compile reuses it while the stdlib and the compiler are unchanged. The whole stdlib is still checked, so every fault in it is still reported, also in code no program reaches. Checking only what a program reaches was the alternative, and it was turned down.

The tests reuse it too: a run of `ckc test` compiles the stdlib once and every test uses that one compile. Only a test whose own pages replace stdlib units, as a page under `/stdlib/` does in a cktest, compiles that alternate stdlib, for itself.

## Why
Lowering, resolving and checking the whole stdlib cost about 85 of fib's 110 ms in an AOT build, measured on 2026-12-09, so no program compiles in 50 ms while it is redone every time. Checking only what a program reaches would stop reporting faults in stdlib code no program calls. For the tests, in the user's words: "the tests reuse a stdlib, we compile that once. Only if a test uses another stdlib for testing purposes do we compile that alternate stdlib."

## Edges
- serves -> sub-10ms-compiles
- relates-to -> stdlib-option-b
- relates-to -> cktest-format
