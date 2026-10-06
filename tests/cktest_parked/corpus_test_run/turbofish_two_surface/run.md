# Run — turbofish_two_surface

Carried over from the retired `turbofish_two_surface_run.rs`, which asserted this by hand.

The **§1b two-surface turbofish** runtime gate (the turbofish slice): a
single freestanding program exercises BOTH surfaces the amended
`plan_values_02.md` §1b splits on the first character after `::` —

- the letter-led **coercion** `<value>::Type` (`n::usize`, `byte::Int`), the
§1.4 conversion surface that changes the value's type; and
- the angle **specialization** `x::<T>` (`id::<Int>(…)`), the call-site pin
that fills a generic and leaves the value untouched —

and proves they COEXIST in one lowered binary. It also pins **debt #25**
(SOUNDNESS): the `i64 → usize → i64` roundtrip is a same-width (8-byte)
identity, so `back` must survive as `511`; a silent miscompile of that
conversion would flip the exit code off 42.

Structured like `int_convert_run`: every intermediate stays a scalar SSA
local and the answer returns through a `match` over literals (no narrow int
crosses the fn boundary, B2). Exit **42** iff every surface behaved. The
freestanding "Done when" properties (empty NEEDED, empty `nm -u`, no
libc/`ck_rt` symbols, low KB) mirror `int_convert_run.rs`; Docker + host
binutils are hard requirements, so this is not `#[ignore]`d, and a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
