# Run — records_02

Carried over from the retired `records_02_run.rs`, which asserted this by hand.

The **`records_02`** gate — NESTED records + the memory layout of nesting,
over the owner's mandated `Person { …, Address: Address }` shape
(2026-07-24): a record-typed field stores its words INLINE, so `Person` is
one contiguous 88-byte frame and `p.Address.PostalCodeL` is a projection
chain of offset adds.

One fixture, exiting **42** iff every observable held:

- every nested String's `.value.len` returns the DISTINCT length chosen
for THAT field (8/7/12/4/6) through the full chain;
- the nested union-typed field matches its constructed `Billing` arm;
- the nested record builds inline AND from a variable, extracts back out
(`let a2 = p.Address`) intact;
- `sizeof::<NestBox>()` folds the nested String-free record to 24 bytes;
- a distinct non-42 exit names the one broken hop.

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
