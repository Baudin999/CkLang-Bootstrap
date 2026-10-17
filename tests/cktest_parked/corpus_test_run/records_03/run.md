# Run — records_03

Carried over from the retired `records_03_run.rs`, which asserted this by hand.

The **`records_03`** gate — records through `fn` BOUNDARIES + the two
mutation surfaces, the owner's mandated shapes (2026-07-24):
`createPerson() -> Person` (record return), `updatePersonAddress(p,
newAddress) -> Person` (records in, record out, the copying `with`),
`mut … with { FirstName: … }` (single-field in place), and the nested
`mut … with { Address: … with { Type: … } }` (one nested word).

One fixture, exiting **42** iff every step held AND nothing else moved:
each assertion also re-checks the fields that must NOT have changed (the
original `person` after the by-ref call, the siblings after each
`mut … with`), so aliasing or over-writing flips a distinct non-42 exit.

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
