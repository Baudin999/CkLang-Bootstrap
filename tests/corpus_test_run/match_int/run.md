# Run — match_int

Carried over from the retired `match_int_run.rs`, which asserted this by hand.

The **R2b** gate, Int half (`docs/stdlib.md` §9.5): the **branch primitive**,
integer dispatch. A `-> Int` `fn main` binds an integer local with `let`
(R2a), then a value-position `match` on that scalar scrutinee dispatches on
int-literal arms plus a wildcard catch-all — freestanding (no libc, no Rust
std, no `ck_rt`) — and the selected arm's value is the exit code.

`fn main() -> Int { let n = 1; match n { 0 -> 100  1 -> 42  _ -> 7 } }`
exercises int-literal arms (`icmp eq` scrutinee vs each constant), the `_`
residual (an unconditional branch when no literal matched), and the merge
value. The crt `_start` forwards `ck_entry`'s `i64` return to `exit_group`, so
**exit == 42** proves the `1 -> 42` arm was selected (not `0`, not `_`).

The remaining assertions are the freestanding "Done when" properties matching
`let_int_run.rs`: empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB.

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
