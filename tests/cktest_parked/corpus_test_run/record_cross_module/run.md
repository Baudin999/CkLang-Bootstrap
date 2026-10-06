# Run — record_cross_module

Carried over from the retired `record_cross_module_run.rs`, which asserted this by hand.

The **L1 cross-module record-crossing** gate (root cause B): a `record`
declared in a FOREIGN module crosses the module boundary BY VALUE in both
directions and projects. One fixture, exiting **42**: `Helper::mk(42)`
returns an `HRec` out of a foreign module (a record return crossing), and
`Helper::proj` takes it by value and projects `r.a` (a projection off a
record in a foreign-module fn). Before L1 the cross-module lowering path
used an EMPTY record-ABI table, so a foreign record neither crossed nor
projected; L1 threads the real table through. A broken crossing flips the
exit to the distinct non-42 code 1.

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
