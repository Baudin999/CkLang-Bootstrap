# Run — freestanding_concat

Carried over from the retired `freestanding_concat_run.rs`, which asserted this by hand.

The **FS5-Arena** headline gate (`docs/stdlib.md` §8, plan.md §3 row 8): the
FIRST **runtime String construction in a freestanding binary**.

`fn main` builds a String at runtime — `let s = "Hi, " + "ck";` — and
writes it to stdout. The LC4 concat desugaring needs a fresh arena block
for the result, and before this slice that allocation bottomed out in the
Rust `ck_rt_alloc` leaf (a libc-linked symbol), so the shape could not
link freestanding at all. Now the pass retargets the allocation to an
ordinary `Call` on the **CkLang `Arena::alloc`** (the live stdlib's
`Arena.ck` — a bump allocator over `Alloc::os_acquire`/`address_at`/
`load`/`store`, lowered through the whole pipeline like any user fn), and
the `ck_entry` wrapper installs the arena (`Arena::install()` — one `mmap`
plus two header stores) before the body runs — the `docs/lowering.md` §4
`Arena::alloc` seam, closed on the freestanding path.

Asserts the FS "Done when" properties, matching `freestanding_write_run.rs`:
exact stdout bytes, exit 0, empty `NEEDED`, empty `nm -u`, no
libc/`ck_rt` symbols, low KB. Resolves against the **live** freestanding
stdlib (`tests/corpus/stdlib`, which now ships `Arena.ck`).

Docker + host binutils (`readelf`, `nm`) are hard requirements, so this is
not `#[ignore]`d; a process-unique work dir plus a `Drop` guard keep it
parallel-safe and leak-free.

```run
exit: 0
```
