# Run — int_float_add

Carried over from the retired `int_float_add_run.rs`, which asserted this by hand.

The **ruled int→float law** gate (debt #33): a `-> Int` `fn main` dispatches
both heterogeneous delegating impls — `Add<i8, f32, f32>::add` and the
`Add<f32, i8, f32>::add` mirror — through the §1b bare-angle qualified
trait-call surface, and exits `42` iff both `i8→f32` conversions ran EXACTLY
and both f32 sums equal `42.0`. Each impl reshapes its narrow `i8` operand
with an EXPLICIT `Convert<i8, f32>::into` call (cross-class `::T` coercion
stays refused) bottoming out in the pure 1:1 `Floor::fcvt_from_sint` leaf.

`20::i8` must become exactly `20.0::f32`, so `20 + 22.0 == 42.0` in both
operand orders; a broken `fcvt_from_sint` (a bit reinterpret, a wrong target
width) would make a sum diverge from 42.0 and flip the exit off 42. The
remaining assertions are the "Done when" no-libc freestanding properties
(empty `NEEDED`, empty `nm -u`, no libc/`ck_rt` symbols, low KB) — the
int→float conversion is native x86, no libcall. Resolves against the **live**
freestanding stdlib (`tests/corpus/stdlib`).

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
