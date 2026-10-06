# Run — freestanding_main

Carried over from the retired `freestanding_main_run.rs`, which asserted this by hand.

The **FS1** gate: the pinned bare `fn main() -> Unit {}` (`docs/stdlib.md` §7)
links to a **freestanding** static ELF — no libc, no Rust std, no `ck_rt` —
that exits 0 in the Alpine container.

Where `stdout_run.rs` proves the *libc* `fn main` path prints, this proves the
freestanding `fn main` path is genuinely free of any external floor. The
`freestanding_main` corpus app (`mod main` / `fn main() -> Unit {}`) compiles
via the closure run path, whose empty-body `fn main` is emitted as a single
`ck_entry` returning 0 and linked `cc -nostdlib -static -no-pie <obj>
ck_start.o` (the hand-asm crt `crt/ck_start.s`: `_start` + `ck_syscall`).

The assertions are the doc's "Done when" (`docs/stdlib.md` §8, FS1 row):
1. exit 0 in the container (`docker exec`);
2. empty `NEEDED` (`readelf -d`) — no dynamic dependency;
3. no undefined symbols (`nm -u` empty) — catches any Cranelift-synthesized
libcall per `docs/stdlib.md` §4.6 that slipped through unlinked;
4. no libc / `ck_rt` symbols (`nm` has no `ck_rt_*` / `printf` / `malloc` /
`__libc_*`);
5. single-digit → low KB (not the ~2.1 MB libc floor).

Plus the run-reporter UX contract for meta-less binaries (2026-07-05): a bare
`fn main` emits no meta stream, so `ckc run` prints the clearly-marked
`app execution (exec-timed):` ESTIMATE (round-trip minus the docker-exec
baseline) and never the unqualified meta-derived `app execution:` line (6).

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is not
`#[ignore]`d; a process-unique container name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 0
```
