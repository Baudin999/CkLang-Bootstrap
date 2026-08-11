# Run — alloc_named_tuple

Carried over from the retired `alloc_named_tuple_run.rs`, which asserted this by hand.

The **debt #38 named-tuple projection** gate: `Alloc::alloc` is callable end
to end. `Alloc::alloc(a, bytes)` returns a NAMED TUPLE
`(| handle: Handle, arena: Arena |)`; projecting its labelled components was
dead (`p.handle` → E0718, `p.0` → codegen) so `alloc` could not be used.

One fixture, exiting **42**:

- `alloc_named_tuple` — `os_acquire` → `slice` → `arena_over` → `alloc` twice
off the threaded arena. Each `alloc` return is projected for BOTH its scalar
`handle` (a `newtype`-over-scalar component) and its 3-word `arena` record
(whose cursor advances 0 → 8 → 16). Two distinct words are written through
the two projected handles and read back; 11 + 31 = 42 holds only if both
handle projections addressed the right distinct offsets AND the arena-record
projection carried the cursor forward (guarded on `arena.cursor == 16`).

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
