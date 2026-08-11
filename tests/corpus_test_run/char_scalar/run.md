# Run — char_scalar

Carried over from the retired `char_scalar_run.rs`, which asserted this by hand.

The **B3 Char-scalar** gate (`plan_values.md` §3c/§10 Phase B): `Char` is the
third scalar family — real end-to-end across a `fn` boundary, riding the ONE
generic scalar tier (the `Char` leaf's 32-bit unsigned repr, no per-type arm, no new floor
leaf; the ISA row-set stays 23). `Char` is a **distinct primitive** (owner
2026-07-09), not sugar for `u32`: it offers `==`/`Ord` (unsigned over the
code point) and NO arithmetic, and `Char↔u32`/`Int` conversion is EXPLICIT via
the value turbofish. A code point is one 4-byte `I32` word.

One fixture, exiting **42**:

- `char_scalar` — constructs char literals; proves `==` and `Ord` (`<`) over
code points; proves an explicit `Char→u32` (repr identity) and a `u32→Char`
round-trip; and crosses a `fn` boundary both ways — `id(c: Char) -> Char`
(param + return) and `pick() -> Char` (return). Each result proven against
an independently-sourced expected value by a full-width `==` in a `match`
(exit codes truncate to 8 bits), all six true completing the exit-42 chain;
mutating one char operand flips a distinct non-42 exit.

Freestanding "Done when" properties mirror `u8_fn_cross_run.rs`: empty NEEDED,
empty `nm -u`, no libc/`ck_rt` symbols (the char ops are pure native Cranelift
`iconst`/`icmp` — no libcall), low KB. Docker + host binutils (`readelf`,
`nm`) are hard requirements, so this is not `#[ignore]`d; a process-unique
work name plus a `Drop` guard keep it parallel-safe and leak-free.

```run
exit: 42
```
