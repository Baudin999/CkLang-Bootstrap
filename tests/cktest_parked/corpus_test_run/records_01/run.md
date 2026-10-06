# Run — records_01

Carried over from the retired `records_01_run.rs`, which asserted this by hand.

The **`records_01`** gate — record CREATION + MEMORY LAYOUT over the owner's
mandated `Address` shape (2026-07-24): three bounded-`String` fields plus an
all-bare-union field (`Type: AddressType`, one inline tag word — the
P2.3/LC5 `FieldRepr::Variant` case, now also in the shared ABI row law).

One fixture, exiting **42** iff every observable held:

- each field's `.value.len` rep read returns the DISTINCT byte length
chosen for THAT field (12 / 4 / 6) — field offsets by the record fold;
- the union-typed field's tag survives construction + `match` (Work);
- `sizeof::<Meta>()` folds to the String-free record's 16 bytes;
- a distinct non-42 exit names the one broken field.

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
