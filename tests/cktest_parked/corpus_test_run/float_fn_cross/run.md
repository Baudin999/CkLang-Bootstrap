# Run — float_fn_cross

Carried over from the retired `float_fn_cross_run.rs`, which asserted this by hand.

The **A5a float-crosses-a-fn-boundary** gate (`plan_values.md` §10, split
A5): a float crosses a user-`fn` boundary as a single SCALAR WORD — as a
param AND as a return — byte-exact. A float is ONE machine word (f64 = 8
bytes; f8/f16/f32 the lowered 4-byte f32 repr), so this is a single-word
crossing, NOT the multi-word POD case (A6). The driver's return-repr allow-set
gains the float scalar word and the ABI mirrors `Int`'s single-word crossing,
type-directed on the width — no floor leaf (the ISA row-set stays 23).

One fixture, exiting **42**:

- `float_fn_cross` — `id(x: f64) -> f64` round-trips a f64 param; `dbl(x: f64)
-> f64 { x + x }` folds `fadd` on the param's DECLARED width and returns the
f64 result; `dblf32(x: f32) -> f32 { x + x }` proves the NARROW f32 repr
crosses too. Each result proven against a pinned exactly-representable
literal via a full-width `==` in a `match` (exit codes truncate to 8 bits),
all three true completing the exit-42 chain.

Freestanding "Done when" properties mirror `float_arith_run.rs`: empty NEEDED,
empty `nm -u`, no libc/`ck_rt` symbols (the float ops are pure SSE — no
Cranelift libcall), low KB. Docker + host binutils (`readelf`, `nm`) are hard
requirements, so this is not `#[ignore]`d; a process-unique work name plus a
`Drop` guard keep it parallel-safe and leak-free.

```run
exit: 42
```
