# Run — while_bound

Carried over from the retired `while_bound_run.rs`, which asserted this by hand.

The **MA1.2 `while<N>`** gate (`plan.md` row 14a, the loop-lowering half):
a freestanding `-> Int` `fn main` runs a bounded loop whose state lives in
MEMORY (there is no `let mut` — `Memory::store`/`load` over an
`os_acquire`d word), desugared **in the pass** to LC2 Floor-core blocks
with a back-edge (the byte-copy-loop shape generalized: head(i) param,
per-iteration condition re-evaluation, the ENFORCED `i < N` guard, the
`Jump head(i+1)` back-edge) and emitted mechanically — ZERO new codegen.

One fixture, exiting **42**:

- `while_bound` — a 64-byte region's word 0 accumulates `+7` per pass
(`0 → 42` in six iterations, inside the declared bound of 8); the
seventh condition evaluation reads `42 < 42` = false and exits; the
tail loads the word back as the exit code. The bound-EXCEEDED twin
(`while_bound_exceeded_run.rs`) gates the raise path.

The loop's only calls are the pass-injected floor (`Arena`/`Bounds` are
linked in but the happy path never raises), so the freestanding "Done
when" properties mirror `with_update_run.rs`: empty NEEDED, empty
`nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
(`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe and
leak-free.

```run
exit: 42
```
