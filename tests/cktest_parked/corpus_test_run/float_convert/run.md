# Run — float_convert

Carried over from the retired `float_convert_run.rs`, which asserted this by hand.

The **A4/A4c float width-conversion** gate (`plan_values.md` §3a/§10 Phase
A): the value turbofish `expr::<T>` — the universal pin on a value — narrows
a float (`f64 -> f32` via Cranelift `fdemote`) and widens one (`f32 -> f64`
via `fpromote`) at the **primitive-op tier** — NOT a floor leaf, so the ISA
row-set is unchanged. The pin uses the canonical **lowercase** scalar
spelling (`::<f32>` / `::<f64>`; A4c).

One fixture, exiting **42**:

- `float_convert` — a **precision-loss** gate that cannot pass trivially
(A4c). It narrows `0.1` (INEXACT in f32) to f32 and widens it back: the
f64 -> f32 -> f64 round-trip must **break equality** (`b == 0.1` is
FALSE) — proof the `::<f32>` pin genuinely converts and does not silently
fold to identity (the pre-A4c defect, which kept everything f64 so
`12.0 == 12.0` passed with no `fdemote`/`fpromote` emitted). A same-width
`n == 0.1::<f32>` is TRUE (the narrow lands the right f32) and an EXACT
`0.5` round-trip is TRUE (exactly-representable values survive), so the
gate discriminates in BOTH directions — neither "always identity" nor
"always corrupt" can satisfy it. All three complete the exit-42 chain; a
wrong direction or a smeared word breaks a distinct check.

Freestanding "Done when" properties mirror `float_arith_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols (the conversions are pure SSE
— `cvtsd2ss`/`cvtss2sd` — with no Cranelift libcall), low KB. Docker + host
binutils (`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d;
a process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
