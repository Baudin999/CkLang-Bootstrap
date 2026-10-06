# Run — float_arith

Carried over from the retired `float_arith_run.rs`, which asserted this by hand.

The **A3 float literal + arithmetic** gate (`plan_values.md` §3a/§10 Phase
A): a `FloatLit` lowers via the one generic scalar-word path and `+ - * /
== <` lower to Cranelift's native `fadd`/`fsub`/`fmul`/`fdiv`/`fcmp` at the
**primitive-op tier** — NOT a floor leaf, so the ISA row-set is unchanged.

One fixture, exiting **42**:

- `float_arith` — computes `2.0+2.0`, `4.0-1.5`, `3.0*0.5`, `1.0/4.0` and
proves each against a **pinned** exactly-representable dyadic literal via a
full-width `==` in a `match` (exit codes truncate to 8 bits, so exit
arithmetic alone cannot see a word-smear), plus one ordered `<` — all five
true completing the exit-42 chain.

Freestanding "Done when" properties mirror `u8_roundtrip_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols (the float ops are pure SSE2 —
`fadd`/`fcmp` — with no Cranelift libcall, the SSE4.1 rounding mitigation in
`ck_codegen`), low KB. Docker + host binutils (`readelf`, `nm`) are hard
requirements, so this is not `#[ignore]`d; a process-unique work name plus a
`Drop` guard keep it parallel-safe and leak-free.

```run
exit: 42
```
