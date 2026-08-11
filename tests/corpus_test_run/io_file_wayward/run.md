# Run — io_file_wayward

Carried over from the retired `io_file_wayward_run.rs`, which asserted this by hand.

The **IO-floor-widening** runtime gate (owner 2026-07-19): the FIRST runtime
proof that `Floor::read_bytes` lowers and runs. A `-> Int` `fn main` writes a
1000-byte deterministic file (byte i = i mod 251) via `Floor::openat` /
`write_bytes` / `close`, reopens it read-only, and STREAMS it through a
pure-CkLang 4-way `Wayward` with 256-byte slots (1000 = 3×256 + 232 —
deliberately NOT slot-aligned). Each iteration `read_bytes(fd, current(w),
256)` slots the next chunk into the active way; the returned count runs 256,
256, 256, 232, then 0 (EOF). It exits `42` iff all four hold: 1000 bytes
streamed, EOF reached, the running checksum equals the precomputed `124506`,
and every `lookback(w, 1)` re-read of the previous chunk still held its
pattern value (the ways stay resident until rotated out) — so the wayward
streams a file of "unknown" size through FIXED rotating slots. A width-wrong
or mis-slotted read would corrupt the checksum and flip the exit.

The remaining assertions are the "Done when" no-libc freestanding
properties (empty `NEEDED`, empty `nm -u`, no libc/`ck_rt` symbols, low KB).
Resolves against the **live** freestanding stdlib (`tests/corpus/stdlib`,
which now carries `Wayward.ck`).

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
