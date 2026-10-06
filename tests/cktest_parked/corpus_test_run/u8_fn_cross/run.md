# Run — u8_fn_cross

Carried over from the retired `u8_fn_cross_run.rs`, which asserted this by hand.

The **B2 narrow-int-crosses-a-fn-boundary** gate (`plan_values.md` §3b/§10
Phase B): a narrow integer crosses a user-`fn` boundary as its REAL Cranelift
width — as a param AND as a return — byte-exact. A `u8`/`i8` is one genuine
`I8` word, a `u16` one `I16`; there is NO i64 flatten (the rejected cheat). The
crossing rides a width-carrying integer const (`21::<u8>` → an `I8` `iconst`)
plus the ONE generic scalar ABI (`ClifRepr::of_leaf` selects the Cranelift type
for int AND float alike), type-directed on the width — no floor leaf (the ISA
row-set stays 23), no `match type_name`.

One fixture, exiting **42**:

- `u8_fn_cross` — `id(x: u8) -> u8` round-trips a byte; `dbl(x: u8) -> u8 { x +
x }` runs a native `I8 iadd` on the param and returns the byte result;
`id16(x: u16) -> u16` and `id8s(x: i8) -> i8` cross a `u16` and a signed `i8`,
proving the family. Each result proven against a pinned literal via a
full-width `==` in a `match` (exit codes truncate to 8 bits), all four true
completing the exit-42 chain.

Freestanding "Done when" properties mirror `float_fn_cross_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols (the int ops are pure native
Cranelift — no libcall), low KB. Docker + host binutils (`readelf`, `nm`) are
hard requirements, so this is not `#[ignore]`d; a process-unique work name plus
a `Drop` guard keep it parallel-safe and leak-free.

```run
exit: 42
```
