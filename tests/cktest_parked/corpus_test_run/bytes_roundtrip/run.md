# Run — bytes_roundtrip

Carried over from the retired `bytes_roundtrip_run.rs`, which asserted this by hand.

The **MA1.5 `Bytes.ck`** gate (`plan.md` row 14a item (4)): the
PURE-CkLang byte-copy unit — a `while<65536>` over a memory-held cursor
and the `::<u8>` width — round-trips region-to-region AND
String-to-region, each property proven by full-width `==`.

One fixture, exiting **42**:

- `bytes_roundtrip` — `Bytes::copy(src, dst, 3, 2)` places bytes at the
offset AND stops at `len` (the third src byte must not arrive);
`Bytes::copy(Bytes::of_str(s), dst, 6, Bytes::str_len(s))` runs a
runtime-length copy of a String's content bytes through the two
ABI-word leaves — exactly the `Meta.ck` `append_str` rewrite shape.

Freestanding "Done when" properties mirror `while_bound_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
