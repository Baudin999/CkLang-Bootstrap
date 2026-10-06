# Run — freestanding_crash_meta

Carried over from the retired `freestanding_crash_meta_run.rs`, which asserted this by hand.

The **FS6** headline gate (`docs/stdlib.md` §8, plan.md §3 row 9): a freestanding
program emits a **host-readable meta record** whose wire framing is genuinely
CkLang.

`tests/corpus/freestanding_crash_meta`'s `fn main` calls the CkLang meta
floor `Meta::crashed(7)` — the bootstrap per-event emit fn. It `openat`s the
run's `meta.stream` and frames one `ActorCrashed` record (wire tag 10) into
an `mmap`'d region with `Memory::store` word writes, then `Floor::write_bytes`
appends its 37 bytes. Before FS6 the wire codec was `ck_rt::wire::frame` in
Rust; now it is lowered CkLang (`Meta.ck`), linked into a freestanding binary
whose only asm is the `ck_syscall` trampoline.

The host decodes the stream with the SAME unchanged reader
([`ck_driver::meta`] / [`ck_rt::wire`]) and asserts the `ActorCrashed`
fields — bit compatibility with the Rust writer is the contract. It also
asserts the freestanding ELF properties (empty `NEEDED`, empty `nm -u`, no
libc/`ck_rt` symbols, low KB), matching `freestanding_concat_run.rs`.

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is
not `#[ignore]`d; a process-unique work dir plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 0
```
