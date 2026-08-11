# Run — date_literal

Carried over from the retired `date_literal_run.rs`, which asserted this by hand.

The **exotic-literal FOLD** gate (`plan_literals` §5, slice 8d-i·b): a
`newtype`'s claimed literal const-folds to an immediate at compile time.

`fn main() -> Int { let d: Date = 2026-07-20; d.value }` — the `2026-07-20`
date literal is claimed by the stdlib's `impl Literal<Date>`. The CkLang
matcher (run at compile time by the bounded evaluator) lexes it to ONE
`TypedLit` token, and the SAME claim's `from_literal`
(`Date(days_from_civil(y, mo, d))`) is const-folded over the segmented
captures — `days_from_civil(2026, 7, 20) = 20654` days since 1970-01-01. The
fold lowers to a SINGLE `iconst 20654` (`0x50ae`) by the generic value-type
law: NO runtime call to `days_from_civil`, NO parser, NO per-literal codegen
arm — the same fold a `Char` const rides. `.value` reads the scalar-rep
newtype's underlying word, so `main` returns `20654`; the process exit code is
its low byte, `20654 & 0xFF = 174`.

The gate proves three things: (1) the program RUNS and exits 174 — so the
literal lexed, folded, and lowered; (2) the entry carries the folded word as
an IMMEDIATE (`0x50ae` in the disassembly) — the fold is a fold; (3) no
`days_from_civil` symbol survives — nothing was deferred to runtime. Plus the
freestanding properties (empty NEEDED, no undefined / libc / `ck_rt` symbols,
low KB), matching `let_int_run.rs`.

Docker + host binutils (`readelf`, `nm`, `objdump`) are hard requirements, so
this is not `#[ignore]`d; a process-unique container name plus a `Drop` guard
keep it parallel-safe and leak-free.

```run
exit: 174
```
