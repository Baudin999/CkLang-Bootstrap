# Run — record_fn_cross

Carried over from the retired `record_fn_cross_run.rs`, which asserted this by hand.

The **FC-a record-ABI by-value** gate (plan slice 5, first half): a POD
`record` crosses a user-fn call boundary BY VALUE in both directions — the
argument is FLATTENED to its field words and REPACKED into a fresh
callee-side frame the callee owns; the return crosses as the callee frame's
flattened words, which the caller REPACKS into its own frame. No frame
pointer crosses; selection is on shape/width, never a type name.

One fixture, exiting **42**:

- `record_fn_cross` — `swap(Point { x: 2, y: 40 })` reads p.y / p.x, builds
`Point { x: 40, y: 2 }`, returns it by value; the caller projects q.x (40)
and q.y (2) → 40 + 2. The swap makes it discriminating: a broken crossing
flips exactly one `==` check to a distinct non-42 exit.

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
