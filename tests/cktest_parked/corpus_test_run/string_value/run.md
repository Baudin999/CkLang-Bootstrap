# Run — string_value

Carried over from the retired `string_value_run.rs`, which asserted this by hand.

The **newtype-convention run gate** (`Types.ck`, TWO CONVENTIONS): a
`newtype`'s two synthetic surfaces — the rep READ `v.value` and the rep
CONSTRUCTION `N(r)` — lower and RUN, end to end, over a real `String`.

One fixture, exiting **42**:

- `string_value` — a `-> Int` `fn main` reads `hello.value.len` off a
`String` literal (the flat→frame rep read on a genuine two-word `Str`
value), then constructs `String((| 3, 34 |))` and ROUND-TRIPS it by reading
BOTH `made.value.position` (3) and `made.value.len` (34) back out (the
frame→flat construction bridge). `3 + 34 + 5 = 42` holds only if every word
survived both bridges at the right offset; a swap or a dropped word flips
the exit to a distinct diagnosable code.

Both surfaces are GENERIC over the rep's word layout (a rep read materializes
the flat newtype words into a rep frame the projection loads out of;
construction materializes the rep frame and loads the newtype's native flat
words back) — no `String` / `value` name appears in codegen.

The freestanding "Done when" properties mirror the other stones: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
