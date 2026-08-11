# Run — match_bool

Carried over from the retired `match_bool_run.rs`, which asserted this by hand.

The **R2b** gate, Bool half (`docs/stdlib.md` §9.5): the **branch primitive**. A
`-> Int` `fn main` whose body is a value-position `match` on a **Bool**
scrutinee (a comparison `a > b`) with literal `true` / `false` arms, lowered
to Cranelift blocks + `brif` + a merge-block param — freestanding (no libc, no
Rust std, no `ck_rt`) — and the selected arm's value is the exit code.

`fn main() -> Int { let a = 1; let b = 2; match a > b { true -> 1  false -> 42 } }`
exercises the whole chain: the comparison produces the `Bool` scrutinee, the
literal arms compare it, the `brif` selects the `false` arm (`a > b` is false),
and its value flows out the merge param. The crt `_start` forwards `ck_entry`'s
`i64` return to `exit_group`, so **exit == 42** proves the branch selected
correctly (the Arena.ck `true` / `false` tail shape).

The remaining assertions are the freestanding "Done when" properties matching
`let_int_run.rs`: empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB.

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
