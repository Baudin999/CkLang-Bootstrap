# Run — for_loop

Carried over from the retired `for_loop_run.rs`, which asserted this by hand.

The **MA1.2b `for`** gate (`plan.md` row 14a): a freestanding `-> Int`
`fn main` runs BOTH lowered `for` shapes — a literal-endpoint range
(static trip count) and a LIST LITERAL (static element count, each
element loaded at `buffer + i × stride` into the binder) — accumulating
through the Memory floor, desugared **in the pass** to LC2 Floor-core
blocks with a back-edge and emitted mechanically — ZERO new codegen.

One fixture, exiting **42**:

- `for_loop` — `for i in 0..5` contributes 0+1+2+3+4 = 10, then
`for x in [10, 11, 11]` adds 32; the tail loads the region word back
as the exit code. Both loops are statically bounded — bounded by
construction, no runtime guard (the `while<N>` twin gates that).

Freestanding "Done when" properties mirror `while_bound_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
