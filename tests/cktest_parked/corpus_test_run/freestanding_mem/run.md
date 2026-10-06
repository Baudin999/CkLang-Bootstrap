# Run — freestanding_mem

Carried over from the retired `freestanding_mem_run.rs`, which asserted this by hand.

The **FS4** gate (`docs/stdlib.md` §8, Phase FS-3, the Memory floor): a `-> Int`
`fn main` mmaps a region, **stores then loads** a value through the machine-op
leaves, munmaps, and the loaded value is observable as the process exit code —
freestanding, no libc, no Rust std, no `ck_rt`.

HONEST cross-mmap round-trip: the store and load are split into `put` and
`get`, each taking the region BY VALUE and recomputing `Floor::address_at(r,
4096)` in its OWN frame. Under the dropped-base bug (`address_at` = &frame + at)
`put` and `get` would address two DIFFERENT stack frames, so `get` would read
garbage — not 42; only a `address_at` that reads `r.offset` makes both resolve
to the SAME mmap address (the non-zero offset also proves it is added on top
of `r.offset`). `Floor::store`/`load`/`address_at` lower to single Cranelift
ops; `Alloc::os_acquire`/`os_release` lower to `mmap`(9)/`munmap`(11) via the
hand-asm `ck_syscall` trampoline. The crt `_start` forwards `ck_entry`'s
`i64` return to `exit_group`, so:

**exit code == the stored value (42)** proves the round-trip really crossed
mmapped memory; a `munmap` that faulted would abort before the tail, so 42
also proves `os_release` ran.

The remaining assertions are the doc's "Done when" no-libc properties, matching
`freestanding_log_run.rs`: empty `NEEDED`, empty `nm -u`, no libc/`ck_rt`
symbols, low KB. Resolves against the **live** freestanding stdlib
(`tests/corpus/stdlib`, which ships `Alloc.ck`/`Alloc.ckh`).

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
