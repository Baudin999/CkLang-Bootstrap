# Run — while_bound_exceeded

Carried over from the retired `while_bound_exceeded_run.rs`, which asserted this by hand.

The **MA1.2 bound-ENFORCEMENT** gate (the `arena_oom` twin): a `while<N>`
whose condition never goes false runs exactly N iterations, then the loop
guard's exceeded path calls the live stdlib's `Bounds::exceeded` — a
**real raise through the LC10 machinery**
(`Panic::raise(IterationBound::Exceeded, …)`), observed at the entry
boundary — never a spin (the exact CPU burn docs/decisions/decisions-scheduler-model.md
bans: an unenforced declared bound would let the loop run forever) and
never a silent exit 0.

`while_bound_exceeded`'s `fn main` loops `while<4>` on a condition its
body keeps true; with no `trap` installed anywhere in the calling stack,
the pending raise propagates (the guard's injected call is followed by
the pass-emitted LC10 cell check) to the freestanding `ck_entry`
boundary, which reports `<error>: <hint>` on **stderr** and exits **101**
(`CRASH_EXIT`). This gates the raise-on-exceed semantics.

Docker is a hard requirement, so this is not `#[ignore]`d; a
process-unique work dir plus a `Drop` guard keep it parallel-safe.

```run
exit: 101
stdout: ""
stderr_contains: "IterationBound::Exceeded"
stderr_contains: "iteration bound `while<N>` was exceeded"
```
