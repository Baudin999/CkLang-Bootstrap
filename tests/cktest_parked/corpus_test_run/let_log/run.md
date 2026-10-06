# Run — let_log

Carried over from the retired `let_log_run.rs`, which asserted this by hand.

The **R2a** gate, effect half (`docs/stdlib.md` §9.5): a `-> Unit` `fn main` binds
a `String` local with `let`, then reads it back as an effect-call argument —
proving a multi-word `(ptr, len)` `let` survives the block walk and flows into
`Log::info` through `emit_effect`'s statement loop (the twin of `let_int`'s
value walker). It prints those exact bytes freestanding and exits 0.

`fn main() -> Unit effect Log { let msg = "…"; Log::info(msg); }` dispatches
`Log::info` to the CkLang provider `StdoutLog::info` (`Floor::write_bytes(1, msg words)`),
which lowers to ONE `write`(1) syscall via the hand-asm `ck_syscall`
trampoline — no libc, no Rust std, no `ck_rt`.

The assertions mirror `freestanding_write_run.rs`: exact captured stdout, exit
0, empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. It resolves
against the **live** freestanding stdlib (`tests/corpus/stdlib`).

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 0
```
