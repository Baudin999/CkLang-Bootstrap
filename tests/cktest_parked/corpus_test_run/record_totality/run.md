# Run — record_totality

Carried over from the retired `record_totality_run.rs`, which asserted this by hand.

The **L1 record-lowering-totality** gate: the record lowering law is total
over the type-checked expression grammar. One fixture, exiting **42**, whose
`fn main` exercises five forms that each failed to lower before L1 — a
nested constructor + projection chain, a record literal field that is a call,
a record literal passed as a call argument, an inline record-returning-call
projection (`mk().a`), and a record-returning `= expr` callee the caller
projects. Each form's value is checked independently, so a regression in any
one flips the exit to a distinct non-42 code (1..4).

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
