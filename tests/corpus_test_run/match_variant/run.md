# Run — match_variant

Carried over from the retired `match_variant_run.rs`, which asserted this by hand.

The **R2d** gate, bare-variant arms (`docs/stdlib.md` §9.5): the **branch
primitive**, variant-tag dispatch. A `-> Int` `fn main` calls a user fn whose
tail `match` dispatches an `Int`-shaped variant scrutinee (a bare `Color` is
its P2.3 tag word) on bare-variant head arms — freestanding (no libc, no Rust
std, no `ck_rt`) — and the selected arm's value is the exit code.

`data Color { Red, Green, Blue }`,
`fn pick(c: Color) -> Int { match c { Color::Red -> 1  Color::Green -> 42
Color::Blue -> 3 } }`, `fn main() -> Int { pick(Color::Green) }` exercises the
variant-arm dispatch (`icmp eq` scrutinee-tag vs each arm's resolved tag +
merge param) over the exhaustive closed `{ Red, Green, Blue }` set (no `_`, so
the impossible fallthrough is a `trap`). The crt `_start` forwards `ck_entry`'s
`i64` return to `exit_group`, so **exit == 42** proves the `Color::Green -> 42`
arm (tag 1) was selected — not `Red` (tag 0), not `Blue` (tag 2).

The remaining assertions are the freestanding "Done when" properties matching
`match_int_run.rs`: empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low
KB.

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
