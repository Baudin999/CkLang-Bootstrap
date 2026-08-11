# Run — freestanding_write

Carried over from the retired `freestanding_write_run.rs`, which asserted this by hand.

The **FS2** gate (`docs/stdlib.md` §8, Phase FS-2): a `fn main` that calls
`Floor::write_bytes(1, <literal words>)` prints those exact bytes to stdout via a
**compiler-emitted syscall** — freestanding, no libc — and exits 0.

Where `freestanding_main_run.rs` proves the *empty* `fn main` links no-libc
(FS1) and `stdout_run.rs` proves the *libc* `fn main` path prints, this proves
the freestanding `fn main` path DOES observable I/O: `Floor::write_bytes(1, …)`
lowers to `call ck_syscall(1, 1, ptr, len)` (the hand-asm trampoline holds the
sole `syscall` instruction), the literal's bytes live in rodata, and the
binary keeps FS1's freestanding properties. It resolves against the **live**
freestanding stdlib (`tests/corpus/stdlib`, which now ships `Sys.ck`/`Sys.ckh`).

The assertions are the doc's "Done when":
1. captured container stdout is exactly the literal's bytes;
2. exit 0 in the container (`docker exec`);
3. empty `NEEDED` (`readelf -d`) — no dynamic dependency;
4. no undefined symbols (`nm -u` empty);
5. no libc / `ck_rt` symbols (`nm` has no `ck_rt_*` / `printf` / `malloc` /
`__libc_*`);
6. low KB (not the ~2.1 MB libc floor).

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 0
```
