# Run — floor_width_ops

Carried over from the retired `floor_width_ops_run.rs`, which asserted this by hand.

The **direct width-coercion floor leaves** gate: a `-> Int` `fn main` pins
`Floor::ireduce` / `Floor::sextend` / `Floor::uextend` directly (`<From, To>`)
and rides each through the `Format::Convert` codegen strategy — the single
named Cranelift op emitted verbatim, its target width the leaf's RESULT type.

Distinct from `int_convert` (the value-level `e::T` coercion law, which rides
the `ScalarConvert` node): this stone exercises the leaf FUNCTIONS. The 0xFF
byte widened two ways — `uextend` → 255, `sextend` → -1 — discriminates the
two widen leaves; `ireduce` narrowing 511 → 255 discriminates the narrow.
Exit 42 holds only if all four conversions are the genuine machine op (a
wrong direction or a swapped extend breaks the exit-42 chain — see the corpus
Main.ck). `ireduce`/`sextend`/`uextend` lower to no external symbol at all, so
the binary stays freestanding: empty NEEDED, empty `nm -u`, no libc/`ck_rt`.
Docker + host binutils are hard requirements, so this is not `#[ignore]`d.

```run
exit: 42
```
