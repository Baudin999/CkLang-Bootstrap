# Run — u8_roundtrip

Carried over from the retired `u8_roundtrip_run.rs`, which asserted this by hand.

The **MA1.4 `U8` byte-width** gate (`plan.md` row 14a item (3), the FS4
pattern's third machine-op width): `Floor::{load,store,
address_at}::<u8>` round-trip individual BYTES through a region, each
width PROVEN by full-width `==` (exit codes truncate to 8 bits, so
exit arithmetic alone cannot see a word-smear).

One fixture, exiting **42**:

- `u8_roundtrip` — pre-fill a word (511 = FF 01 …), a **type-accurate**
one-byte store of a genuine `I8` `42::<u8>` over byte 0 only (B2b: no
`istore8` truncating an i64 word; `word == 298` proves the one-byte
store), a genuine `I8` load of it back (`low == 42::<u8>` proves the byte
load — a smeared word load reads 298), the neighbor byte survives
(`high == 1::<u8>`), and `size_of::<u8>()` = 1 twice completes 40 + 1 + 1.

Freestanding "Done when" properties mirror `while_bound_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
