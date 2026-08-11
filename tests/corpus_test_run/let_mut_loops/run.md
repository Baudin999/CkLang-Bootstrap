# Run — let_mut_loops

Carried over from the retired `let_mut_run.rs`, which asserted this by hand.

The **`let mut` + `with mut` local-mutation** gate (`docs/syntax.md` ·
"Mutation: `with` and `with mut`"): a mutable scalar local binds with
`let mut` and is rebound in place with `with mut`, freestanding — no libc, no
Rust std, no `ck_rt` — and the returned `Int` is the exit code.

Two apps, one law. A `let mut` local is a REGISTER value threaded through
Floor-IR block params (owner ruling, 2026-07-18 option b): a read is a `Ref`
(no `Load`), a `with mut` an SSA rebind (no `Store`), and every in-scope
mutable local threads through loop heads / match merges as a block param
(`ck_lower::mut_lower`); codegen is untouched (the pass emits ordinary block
params). Actor `state` fields keep the store law (memory):

* `let_mut_local` — the straight-line rebind `i with mut 6; i with mut i + 1`
→ **exit 7** (the retired aspirational stone).
* `let_mut_loops` — the loop-carried shapes: a counter + accumulator across a
`while<N>` back-edge, a mutation INSIDE a `match` arm (threaded through the
arms' merge), a mut threaded through TWO nested loop heads, and an
accumulator READ AFTER the loop (its value rides the head param out past
the loop exit). Every check holds → **exit 42**.

Docker + host binutils (`readelf`, `nm`) are hard requirements, so these are
not `#[ignore]`d; a process-unique container name plus a `Drop` guard keep
them parallel-safe and leak-free.

```run
exit: 42
```
