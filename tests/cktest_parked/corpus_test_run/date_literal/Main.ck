// date_literal — the exotic-literal FOLD proof (plan_literals §5, slice 8d-i·b).
//
// A `2026-07-20` date literal — claimed by `newtype Date = i64`'s `impl
// Literal<Date>` in the stdlib — is lexed to ONE `TypedLit` token by the CkLang
// matcher and CONST-FOLDED at compile time by the same claim's `from_literal`
// (`Date(days_from_civil(y, mo, d))`, run through the bounded evaluator over the
// segmented captures). The fold is a pure compile-time computation: it lowers to
// a single `iconst` of the epoch-day count, NO runtime call to `days_from_civil`,
// NO parser, NO per-literal codegen arm — the same value-type law a `Char` rides.
//
// `days_from_civil(2026, 7, 20) = 20654` (days since 1970-01-01, = 0x50AE). The
// folded word IS a single `iconst 20654` in the entry — no runtime call to
// `days_from_civil`, no parser. `.value` reads the scalar-rep newtype's underlying
// word (a zero-instruction identity retype), so `main` returns 20654; the process
// exit code is its low byte, `20654 & 0xFF = 174`. A green 174 proves the whole
// pipeline lexed the literal, folded it at compile time, and lowered it to an
// immediate; had it not folded it would lower fail-soft to `Unsupported` and
// codegen would reject it — never a running 174. Gated by
// `ck_driver/tests/date_literal_run.rs`, which also confirms the `0x50ae`
// immediate (the fold) and the ABSENCE of any `days_from_civil` runtime call.

mod Main

fn main() -> Int {
  let d: Date = 2026-07-20;
  d.value
}
