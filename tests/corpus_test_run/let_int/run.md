# Run — let_int

Carried over from the retired `let_int_run.rs`, which asserted this by hand.

The **R2a** gate, value half (`docs/stdlib.md` §9.5): a `-> Int` `fn main` binds
integer locals with `let` and returns arithmetic through them, freestanding —
no libc, no Rust std, no `ck_rt` — and the returned value is the exit code.

`fn main() -> Int { let a = 20; let b = a + 22; b }` exercises the run-path
`let`: a scalar local slot, a DEPENDENT `let` whose initializer reads the
earlier `a` back out of the map, and a tail that reads a local. The crt
`_start` forwards `ck_entry`'s `i64` return to `exit_group`, so **exit == 42**
proves the whole chain lowered (through `emit_block_value`, the value walker).

The remaining assertions are the freestanding "Done when" properties matching
`freestanding_mem_run.rs`: empty NEEDED, empty `nm -u`, no libc/`ck_rt`
symbols, low KB. It has no imports, so either stdlib resolves it; the run pins
the live freestanding stdlib for consistency with the other `fn main` gates.

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
