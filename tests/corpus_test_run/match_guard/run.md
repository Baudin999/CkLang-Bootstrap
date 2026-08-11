# Run — match_guard

Carried over from the retired `match_guard_run.rs`, which asserted this by hand.

The **R2d** gate, `when` guards (`docs/stdlib.md` §9.5): the **branch primitive**,
guard fall-through. A `-> Int` `fn main` calls a user fn whose tail `match`
carries a `when`-guarded binder arm plus a wildcard cover — freestanding (no
libc, no Rust std, no `ck_rt`) — and both guard branches are proven by the
exit code.

`fn classify(n: Int) -> Int { match n { x when x > 10 -> 1  _ -> 42 } }`,
`fn main() -> Int { classify(20) + classify(5) }`. A guarded arm evaluates its
guard AFTER the pattern matches; a `false` guard falls through to the next arm.
`classify(20)`: the binder matches, guard `20 > 10` is TRUE, yielding `1`.
`classify(5)`: the binder matches, guard `5 > 10` is FALSE, falling through to
`_` and yielding `42`. The crt `_start` forwards `ck_entry`'s `i64` return to
`exit_group`, so **exit == 43** (`1 + 42`) proves BOTH the guard-TRUE body
(`1`) AND the guard-FALSE fall-through to the wildcard cover (`42`) — any other
branch selection yields a different sum.

The remaining assertions are the freestanding "Done when" properties matching
`match_int_run.rs`: empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low
KB.

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 43
```
