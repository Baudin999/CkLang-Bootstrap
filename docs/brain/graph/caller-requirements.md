---
kind: idea
subjects: [proofs-and-safety]
named-by: user
born: 2026-11-12
session: a5966d0e-bdf1-4948-b147-06e6c7e3b126
---
# A claim a function cannot prove from its own parameters becomes a requirement each call site proves

```
fn add(a: i32, b: i32) -> i32 = a + b      // add requires a + b fits i32
add(count, 1)                              // count < 100 after the loop test: proven here
add(x, y)                                  // x, y from a mailbox: refused at this call, not in add
```

Inside `add`, `a` and `b` may be any `i32`, so `a + b` can never be proven there. At a call site it usually can. The claim is judged where the values are known, and the refusal lands where an unknown value comes in. A call site that cannot prove the requirement from its own facts passes it on to its own callers. The check leaves the callee's binary once every call proves it. Nothing is widened, and the signature stays as the user wrote it.

The cost is that a signature no longer tells the whole story: what a caller must hold comes from the body, so `ckc flow` and the IDE show it, as `add requires a + b fits i32`.

## Edges
- part-of -> formal-proofs
- refines -> no-runtime-raise
- refines -> arithmetic-spellings
- refines -> flow-proof-lines
