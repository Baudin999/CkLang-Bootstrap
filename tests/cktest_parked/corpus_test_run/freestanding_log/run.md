# Run — freestanding_log

Carried over from the retired `freestanding_log_run.rs`, which asserted this by hand.

The **FS3** gate (`docs/stdlib.md` §8, Phase FS-2, the payoff): a `fn main` that
calls `Log::info("Hello, world")` prints those exact bytes to stdout through a
**real CkLang `Log` provider** — freestanding, no libc — and exits 0.

Where `freestanding_write_run.rs` proves a *direct* `Floor::write_bytes` syscall (FS2),
this proves the whole dispatch chain runs freestanding: `Log::info` dispatches
to its sole provider `StdoutLog::info`, whose body is real CkLang
(`Floor::write_bytes(1, msg words)`) bottoming out in one `write`(1) syscall the compiler
emits via the hand-asm trampoline. Dispatch, user-fn emission (of the
provider), and the syscall leaf are the SAME code path the libc `fn main`
uses; only the `ck_entry` wrapper + the `-nostdlib` link differ (the FS3 thin
fork). It resolves against the **live** freestanding stdlib
(`tests/corpus/stdlib`, which now ships the CkLang `StdoutLog.ck` +
`Log.ck`/`Log.ckh` + `Sys.ck`/`Sys.ckh`).

The assertions are the doc's "Done when":
1. captured container stdout is exactly `Hello, world`;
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
