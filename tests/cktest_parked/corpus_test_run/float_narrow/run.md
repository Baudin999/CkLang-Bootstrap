# Run — float_narrow

Carried over from the retired `float_narrow_run.rs`, which asserted this by hand.

The **A4b narrow-float** gate (`plan_values.md` §3a/§10 Phase A): `f8` and
`f16` are REAL, first-class manifest types (`f8 is not f16 is not f32 is not
f64`) whose machine representation is a LOWERED `f32` — there is no IEEE-8
machine type and an f16 arithmetic/conversion would otherwise need
soft-float libcalls (`__truncsfhf2` / `__extendhfsf2`) a freestanding binary
cannot link. `ValueRepr::Scalar(F8)`/`Scalar(F16)` map to Cranelift `F32`, so
every f8/f16 literal, arithmetic op, and conversion rides native SSE at the
**primitive-op tier** — NOT a floor leaf, so the ISA row-set is unchanged.

One fixture, exiting **42**:

- `float_narrow` — proves, against **pinned** exactly-representable literals
(2.0 / 1.5 / 0.5 / 0.25 / 4.0, exact in both f32 and f64): an f8 `fadd`, an
f16 `fadd`, an f8→f64 and an f16→f64 widen (`fpromote` from the f32 repr),
and an f64→f8 and an f64→f16 narrow (`fdemote` to the f32 repr). f8↔f16↔f32
pins are repr-identity (a pure type change, no machine op). All six true
complete the exit-42 chain; each failure a DISTINCT non-42 code, so a
broken op, a smeared word, or a wrong direction breaks a different check
and the exit code discriminates.

Freestanding "Done when" properties mirror `float_convert_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, and crucially **no
soft-float symbol** (`__truncsfhf2` / `__extendhfsf2` — the narrow-width
conversions are pure SSE over the f32 repr, `cvtss2sd`/`cvtsd2ss`, never a
Cranelift libcall), low KB. Docker + host binutils (`readelf`, `nm`) are
hard requirements, so this is not `#[ignore]`d; a process-unique work name
plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
