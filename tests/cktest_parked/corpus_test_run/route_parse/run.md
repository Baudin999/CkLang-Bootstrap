# Run — route_parse

Carried over from the retired `route_parse_run.rs`, which asserted this by hand.

The **route-parser** stone: the pure-CkLang span-based route matcher
(`tests/corpus/stdlib/RouteParser.ck`) proven end to end. A `-> Int` `fn main`
matches five request paths against typed route patterns — an exact literal
match, a literal mismatch, an extra-segment mismatch, a one-`{id: Int}`
placeholder route (capturing + `parse_int`), a two-placeholder route
(`{id: Int}` + `{slug}`, both spans captured), and a too-few-segments
mismatch — and exits `42` iff EVERY case holds (distinct non-42 codes name the
failing case; see the app header). Patterns/paths enter as `String`s carved
into `Region`s by the live `Bytes::of_str`/`str_len` selectors; captured spans
are `Region`s (2 words — debt #50); the `Int` conversion is digit-accumulate
(no `/`/`%` — debt #51).

The matcher is 100% CkLang over the registered floor ISA (`Floor::load::<u8>`,
`while<N>` loops, a fixed per-call scratch frame) — NO production Rust, NO new
intrinsic, NO floor change. The remaining assertions are the "Done when"
no-libc freestanding properties (empty `NEEDED`, empty `nm -u`, no
libc/`ck_rt` symbols, low KB). Resolves against the **live** freestanding
stdlib (`tests/corpus/stdlib`, including `RouteParser.ck`).

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
