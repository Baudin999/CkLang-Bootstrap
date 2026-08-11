# Run — alloc_roundtrip

Carried over from the retired `alloc_roundtrip_run.rs`, which asserted this by hand.

The **Alloc-surface** gate (the alloc slice): a `-> Int` `fn main` acquires
one OS region, carves a sub-region by offset arithmetic, round-trips seven
DISTINCT-offset words through it via the typed load/store boundary, and
releases the region — freestanding, no libc, no Rust std, no `ck_rt`.

The stone is the honest proof of the `Floor::address_at` operand reshape: a
`Handle` is `region.offset + at`, and each `Alloc::handle` call recomputes it
in its own frame, so the store-side and load-side handles at a given offset
agree only if `address_at` reads `region.offset` from its `Region` argument.
The dropped-base bug (`address_at` = &frame + at) gave each call a different
stack frame → the loads read garbage → the sum is not 42. The seven distinct
values 3+4+5+6+7+8+9 = 42 also discriminate a dropped OFFSET (collision would
change the sum). `Alloc::os_acquire`/`os_release` lower to `mmap`(9)/
`munmap`(11) via the hand-asm `ck_syscall` trampoline; the crt `_start`
forwards `ck_entry`'s `i64` return to `exit_group`, so **exit 42** proves the
whole Alloc carving + handle + store/load surface crossed real mmap memory.

The remaining assertions are the freestanding "Done when" properties matching
the other stones: empty NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low
KB. Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is
not `#[ignore]`d; a process-unique work name plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 42
```
