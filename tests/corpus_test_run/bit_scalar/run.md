# Run — bit_scalar

Carried over from the retired `bit_scalar_run.rs`, which asserted this by hand.

The **B5 bit-scalar** gate (`plan_values.md` §2/§10 Phase B): `bit` is a
first-class scalar VALUE TYPE — a value ∈ {0, 1}, a DISTINCT primitive that
shares `Bool`'s one-word `I8` repr but is a different type, distinguished
statically. A `bit` literal lowers via BOTH surfaces (the annotated
definition `let i: bit = 1` and the value turbofish `1::<bit>`), and a `bit`
crosses a `fn` boundary byte-exact, riding the ONE generic scalar tier (a new
`bit` leaf's size-1 repr over the 1-byte `I8` word, no per-type arm, no new floor
leaf; the ISA row-set stays 23). `bit` offers `==`/`!=` (an unsigned `icmp`
over the word) and NO arithmetic; bitwise `& | ^ ~ << >>` are the bitwise
slice's (B6) concern.

One fixture, exiting **42**:

- `bit_scalar` — constructs `bit` values by annotation (`let one: bit = 1`)
AND by turbofish (`let one2 = 1::<bit>`); proves `==` (an annotated `1` vs a
turbofish `1`, an annotated `0` vs a turbofish `0`) and `!=` (`1 != 0`) over
the word; and crosses a `fn` boundary both ways — `id(b: bit) -> bit`
(param + return) and `hi()`/`lo() -> bit` (a fn returning a bit literal).
Each result proven against an independently-sourced value by a full-width
`==` in a `match` (exit codes truncate to 8 bits), all six true completing
the exit-42 chain; mutating one bit operand flips a distinct non-42 exit.

Freestanding "Done when" properties mirror `bool_scalar_run.rs`: empty NEEDED,
empty `nm -u`, no libc/`ck_rt` symbols (the bit ops are pure native Cranelift
`iconst`/`icmp` — no libcall), low KB. Docker + host binutils (`readelf`,
`nm`) are hard requirements, so this is not `#[ignore]`d; a process-unique
work name plus a `Drop` guard keep it parallel-safe and leak-free.

```run
exit: 42
```
